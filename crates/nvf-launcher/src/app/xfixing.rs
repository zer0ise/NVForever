//! xFix: the box that takes dead masters out of a plugin (`crate::masters`), and puts it back
//! (`crate::edits`).

use super::ask_boxes::{ask_box, small, text_line};
use super::*;
use crate::edits::{self, Edit};
use crate::masters::{self, Done, Fixed, Master};
use std::sync::Arc;

/// A plugin that can be fixed: one in a mod.
struct Row {
    name: String,
    owner: String,
    path: PathBuf,
    /// Its masters that are gone, and those that are only off.
    gone: Vec<String>,
    off: Vec<String>,
}

struct Open {
    row: usize,
    bytes: Arc<Vec<u8>>,
    masters: Vec<(Master, bool)>,
}

type Read = (usize, Result<(Arc<Vec<u8>>, Vec<Master>), String>);

#[derive(Default)]
pub(super) struct XFixing {
    shown: bool,
    find: String,
    rows: Vec<Row>,
    past: Vec<Edit>,
    open: Option<Open>,
    reading: Option<Receiver<Read>>,
    /// What the ticked masters come to, or what stops it.
    trying: Option<Receiver<Result<Fixed, String>>>,
    tried: Option<Result<Fixed, String>>,
}

impl XFixing {
    pub(super) fn asks(&self) -> bool {
        self.shown
    }

    fn close(&mut self) {
        (self.open, self.reading, self.trying, self.tried) = (None, None, None, None);
    }
}

/// `n things`, or `1 thing`.
fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn wrapped(ui: &mut egui::Ui, text: RichText) {
    ui.add(egui::Label::new(text).wrap());
}

/// What is about a master, in words.
fn use_of(m: &Master) -> String {
    match (m.changed, m.links) {
        (0, 0) => "Nothing in this plugin uses it.".into(),
        (0, l) => format!("{} to it.", count(l, "link", "links")),
        (c, 0) => format!("Changes {} of it.", count(c, "record", "records")),
        (c, l) => format!("Changes {} of it, and has {} to it.", count(c, "record", "records"), count(l, "link", "links")),
    }
}

fn list_of(ui: &mut egui::Ui, id: &str, title: &str, why: &str, list: &[Done]) {
    if list.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(RichText::new(title).color(theme::p().text)).id_salt(id).show(ui, |ui| {
        wrapped(ui, small(why));
        for d in list.iter().take(300) {
            wrapped(ui, RichText::new(if d.field.is_empty() { d.record.clone() } else { format!("{}: {}", d.record, d.field) }).small());
        }
        if list.len() > 300 {
            ui.label(small(format!("and {} more", list.len() - 300)));
        }
    });
}

impl App {
    pub(super) fn xfix_button(&mut self, ui: &mut egui::Ui) {
        let tip = "Takes masters that are gone out of a plugin, so the game loads it again. You see what goes before anything changes, and you can put it back.";
        if ui.add_enabled(self.mods.is_some(), theme::button(theme::Kind::Regular, RichText::new("xFix…").small())).on_hover_text(tip).clicked() {
            self.open_xfix(None);
        }
    }

    /// Opens the box, at `name` when a plugin was picked already.
    pub(super) fn open_xfix(&mut self, name: Option<&str>) {
        let (Some(home), Some(game)) = (self.home.clone(), self.game()) else { return };
        self.ensure_master_checks();
        let mods = home.mods();
        let files = master_sources(Some(&mods), &self.mod_rows, &data_plugin_files(&game.data));
        let on: HashSet<String> = self.mods.iter().flat_map(|l| &l.entries).filter(|e| e.active).map(|e| e.name.to_ascii_lowercase()).collect();
        let mut rows: Vec<Row> = files
            .iter()
            .filter_map(|(key, path)| {
                let owner = path.strip_prefix(&mods).ok()?.components().next()?.as_os_str().to_string_lossy().into_owned();
                let name = path.file_name()?.to_string_lossy().into_owned();
                let masters = match self.plugin_masters.get(key) {
                    Some(plugins::Masters::Listed(list)) => list.clone(),
                    _ => Vec::new(),
                };
                let gone = masters.iter().filter(|m| !files.contains_key(&m.to_ascii_lowercase())).cloned().collect();
                let off = masters.iter().filter(|m| files.contains_key(&m.to_ascii_lowercase()) && !on.contains(&m.to_ascii_lowercase())).cloned().collect();
                // A file loose in the mods folder has no mod.
                (!owner.eq_ignore_ascii_case(&name)).then_some(Row { name, owner, path: path.clone(), gone, off })
            })
            .collect();
        rows.sort_by_cached_key(|r| (r.gone.is_empty(), r.off.is_empty(), r.name.to_lowercase()));
        self.box_error = None;
        self.xfixing = XFixing { shown: true, rows, ..Default::default() };
        self.read_past();
        if let Some(i) = name.and_then(|n| self.xfixing.rows.iter().position(|r| r.name.eq_ignore_ascii_case(n))) {
            self.xfix_read(i);
        }
    }

    fn read_past(&mut self) {
        let Some(home) = &self.home else { return };
        match edits::read(&home.root) {
            Ok(all) => self.xfixing.past = all,
            Err(e) => self.box_error = Some(e),
        }
    }

    fn xfix_read(&mut self, row: usize) {
        let Some(path) = self.xfixing.rows.get(row).map(|r| r.path.clone()) else { return };
        self.xfixing.close();
        self.box_error = None;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let read = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display())).and_then(|b| masters::look(&b).map(|m| (Arc::new(b), m)));
            let _ = tx.send((row, read));
        });
        self.xfixing.reading = Some(rx);
    }

    fn xfix_try(&mut self) {
        let Some(open) = &self.xfixing.open else { return };
        let drop: Vec<usize> = open.masters.iter().enumerate().filter(|(_, (_, on))| *on).map(|(i, _)| i).collect();
        (self.xfixing.tried, self.xfixing.trying) = (None, None);
        if drop.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let bytes = open.bytes.clone();
        std::thread::spawn(move || {
            let _ = tx.send(masters::fix(&bytes, &drop));
        });
        self.xfixing.trying = Some(rx);
    }

    pub(super) fn xfix_box(&mut self, ctx: &egui::Context) {
        if let Some((row, read)) = self.xfixing.reading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.xfixing.reading = None;
            match read {
                Ok((bytes, list)) => {
                    let gone = self.xfixing.rows.get(row).map(|r| r.gone.clone()).unwrap_or_default();
                    let masters = list.into_iter().enumerate().map(|(i, m)| { let on = i > 0 && gone.contains(&m.name); (m, on) }).collect();
                    self.xfixing.open = Some(Open { row, bytes, masters });
                    self.xfix_try();
                }
                Err(e) => self.box_error = Some(e),
            }
        }
        if let Some(tried) = self.xfixing.trying.as_ref().and_then(|rx| rx.try_recv().ok()) {
            (self.xfixing.trying, self.xfixing.tried) = (None, Some(tried));
        }
        if self.xfixing.reading.is_some() || self.xfixing.trying.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let mut close = false;
        let escape = ask_box(ctx, "box-xfix", "xFix", 620.0, |ui| {
            if self.xfixing.reading.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the plugin…");
                });
            } else if self.xfixing.open.is_some() {
                self.xfix_plugin(ui);
            } else {
                close = self.xfix_pick(ui);
            }
        });
        if escape && self.xfixing.open.is_some() {
            self.xfixing.close();
            self.box_error = None;
        } else if close || escape {
            self.xfixing = XFixing::default();
            self.box_error = None;
        }
    }

    /// The list of plugins, and what was fixed before. True when the box is to close.
    fn xfix_pick(&mut self, ui: &mut egui::Ui) -> bool {
        wrapped(ui, RichText::new("Takes masters out of a plugin that needs a mod you no longer have. Pick the plugin."));
        ui.add_space(6.0);
        text_line(ui, "xfix-find", &mut self.xfixing.find, "Find a plugin", f32::INFINITY);
        ui.add_space(6.0);
        let find = self.xfixing.find.trim().to_lowercase();
        let mut pick = None;
        let mut flip = None;
        egui::ScrollArea::vertical().id_salt("xfix-rows").max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
            let mut stripe = false;
            for (i, r) in self.xfixing.rows.iter().enumerate().filter(|(_, r)| r.name.to_lowercase().contains(&find) || r.owner.to_lowercase().contains(&find)) {
                stripe = !stripe;
                let row = ui.scope_builder(egui::UiBuilder::new().id_salt(("xfix-row", i)).sense(Sense::click()), |ui| {
                    let fill = if ui.response().hovered() { theme::p().selected } else { row_fill(stripe) };
                    row_frame(theme::box_fill(ui, fill), Stroke::NONE).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        wrapped(ui, RichText::new(&r.name));
                        if !r.gone.is_empty() {
                            wrapped(ui, RichText::new(format!("Needs {}, not installed", r.gone.join(", "))).small().color(theme::p().bad));
                        }
                        if !r.off.is_empty() {
                            wrapped(ui, RichText::new(format!("Needs {}, turned off", r.off.join(", "))).small().color(theme::p().caution()));
                        }
                    });
                });
                if row.response.on_hover_text(format!("In {}", r.owner)).clicked() {
                    pick = Some(i);
                }
            }
        });
        if !self.xfixing.past.iter().any(Edit::of_a_plugin) {
            ui.add_space(4.0);
        } else {
            ui.add_space(6.0);
            egui::CollapsingHeader::new("What xFix and xPatch did before").id_salt("xfix-past").show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("xfix-past-rows").max_height(130.0).show(ui, |ui| {
                    for e in self.xfixing.past.iter().rev().filter(|e| e.of_a_plugin()) {
                        ui.horizontal(|ui| {
                            let covered = edits::covered(&self.xfixing.past, &e.id);
                            let word = if e.undone { "Do again" } else { "Put back" };
                            if ui.add_enabled(!covered, theme::button(theme::Kind::Regular, RichText::new(word).small())).on_disabled_hover_text("Put back the newer change to this plugin first.").clicked() {
                                flip = Some(e.id.clone());
                            }
                            wrapped(ui, small(format!("{}: {}", e.file.rsplit('/').next().unwrap_or(&e.file), e.what)));
                        });
                    }
                });
            });
        }
        self.box_error_line(ui);
        if let Some(i) = pick {
            self.xfix_read(i);
        }
        if let Some(id) = flip {
            self.xfix_flip(&id);
        }
        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(theme::button(theme::Kind::Regular, "Close")).clicked()).inner
    }

    fn xfix_flip(&mut self, id: &str) {
        if self.running() {
            self.box_error = Some("The game is running: close it first.".into());
            return;
        }
        let Some(home) = self.home.clone() else { return };
        self.box_error = None;
        match edits::flip(&home.root, id) {
            Ok(e) => {
                let said = if e.undone { format!("Put back {} as it was before {}.", e.file, e.by) } else { format!("Did it to {} again.", e.file) };
                self.log_mod(&said);
                self.message = Some((said, false));
                self.plugins_changed();
                // The marks in the list are other ones now.
                self.open_xfix(None);
            }
            Err(e) => self.box_error = Some(e),
        }
    }

    /// Headers were written: what was read from them is old.
    pub(super) fn plugins_changed(&mut self) {
        self.master_cache.clear();
        (self.master_key, self.master_files_key) = (None, None);
    }

    /// One plugin: its masters to tick, and what taking them out comes to.
    fn xfix_plugin(&mut self, ui: &mut egui::Ui) {
        let Some(mut open) = self.xfixing.open.take() else { return };
        let Some(row) = self.xfixing.rows.get(open.row) else { return };
        let (name, gone, off) = (row.name.clone(), row.gone.clone(), row.off.clone());
        let lower = name.to_ascii_lowercase();
        let needed = self.plugin_masters.values().filter(|m| matches!(m, plugins::Masters::Listed(list) if list.iter().any(|m| m.eq_ignore_ascii_case(&lower)))).count();
        wrapped(ui, RichText::new(&name).strong());
        wrapped(ui, small("Tick the masters to take out."));
        ui.add_space(6.0);
        let mut changed = false;
        egui::ScrollArea::vertical().id_salt("xfix-masters").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
            // Those that need something come first.
            let mut order: Vec<usize> = (0..open.masters.len()).collect();
            order.sort_by_key(|&i| (!gone.contains(&open.masters[i].0.name), !off.contains(&open.masters[i].0.name)));
            for i in order {
                let (m, on) = &mut open.masters[i];
                let tick = ui.add_enabled(i > 0, egui::Checkbox::new(on, RichText::new(&m.name)));
                changed |= tick.on_disabled_hover_text("The game's own file always stays.").changed();
                ui.indent(("xfix-master", i), |ui| {
                    if gone.contains(&m.name) {
                        wrapped(ui, RichText::new(format!("Not installed. {}", use_of(m))).small().color(theme::p().bad));
                    } else if off.contains(&m.name) {
                        wrapped(ui, RichText::new(format!("Turned off. {} If you still want that mod, turn it on instead.", use_of(m))).small().color(theme::p().caution()));
                    } else {
                        wrapped(ui, small(use_of(m)));
                    }
                });
            }
        });
        ui.add_space(8.0);
        let ticked = open.masters.iter().filter(|(_, on)| *on).count();
        self.xfixing.open = Some(open);
        if changed {
            self.box_error = None;
            self.xfix_try();
        }
        let mut ready = false;
        match &self.xfixing.tried {
            Some(Ok(f)) => {
                ready = true;
                if f.records.is_empty() && f.entries.is_empty() && f.emptied.is_empty() {
                    wrapped(ui, RichText::new("Nothing in the plugin is lost."));
                } else {
                    wrapped(ui, RichText::new("What this takes out of the plugin:"));
                    egui::ScrollArea::vertical().id_salt("xfix-lists").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
                        list_of(ui, "records", &count(f.records.len(), "record", "records"), "Changes to the missing mod's things, and what was placed from them.", &f.records);
                        list_of(ui, "entries", &count(f.entries.len(), "list entry", "list entries"), "Items, effects and links in lists. The rest of each list stays.", &f.entries);
                        list_of(ui, "emptied", &format!("{} left empty", count(f.emptied.len(), "field", "fields")), "These pointed at the missing mod. Most do no harm. If something looks or acts wrong, look here first, and set it in xEdit.", &f.emptied);
                    });
                }
                if needed > 0 && !f.records.is_empty() {
                    ui.add_space(4.0);
                    wrapped(ui, RichText::new(format!("{} on this one, and may look for what goes.", if needed == 1 { "1 other plugin builds".to_string() } else { format!("{needed} other plugins build") })).small().color(theme::p().caution()));
                }
            }
            Some(Err(e)) => wrapped(ui, RichText::new(format!("This one can't be fixed here. {e}")).color(theme::p().bad)),
            None if ticked > 0 => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Trying it…");
                });
            }
            None => wrapped(ui, small("Nothing is ticked.")),
        }
        ui.add_space(4.0);
        wrapped(ui, small("A copy of the plugin as it is now is kept. To put it back, open xFix again."));
        ready &= !self.wait_for_game(ui);
        self.box_error_line(ui);
        ui.add_space(12.0);
        let (mut back, mut fix) = (false, false);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            back = ui.add(theme::button(theme::Kind::Regular, "Back")).clicked();
            fix = ui.add_enabled(ready, gold_button("Fix it", ready)).clicked();
        });
        if back {
            self.xfixing.close();
            self.box_error = None;
        } else if fix {
            match self.xfix_write() {
                Ok(said) => {
                    self.log_mod(&said);
                    self.message = Some((said, false));
                    self.plugins_changed();
                    self.open_xfix(None);
                }
                Err(e) => self.box_error = Some(e),
            }
        }
    }

    fn xfix_write(&mut self) -> Result<String, String> {
        if self.running() {
            return Err("The game is running: close it first.".into());
        }
        let (Some(home), Some(open), Some(Ok(fixed))) = (self.home.clone(), &self.xfixing.open, &self.xfixing.tried) else { return Err("There is nothing to fix.".into()) };
        let row = &self.xfixing.rows[open.row];
        guard_write(&row.path, self.game().as_ref()).map_err(|e| e.to_string())?;
        let file = row.path.strip_prefix(home.mods().join(&row.owner)).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        let out: Vec<&str> = open.masters.iter().filter(|(_, on)| *on).map(|(m, _)| m.name.as_str()).collect();
        let what = format!("took out {}", out.join(", "));
        let edit = Edit { id: backup_stamp(), by: "xFix".into(), what, owner: row.owner.clone(), file, fresh: false, undone: false };
        edits::make(&home.root, edit, Some(&open.bytes), &fixed.bytes)?;
        Ok(format!("Took {} out of {}. xFix can put it back.", out.join(", "), row.name))
    }
}
