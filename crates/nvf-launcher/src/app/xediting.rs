//! xEdit on the player's own list: starting it, and the box that asks what to do with what it
//! changed (`crate::xedit`).

use super::ask_boxes::{ask_box, small};
use super::*;
use crate::xedit::{self, Change, Item, Kind};
use crate::xedit_go::{self, Go, Goer};
use std::sync::mpsc::Sender;

enum Step {
    /// It runs, as this process.
    Open(u32),
    /// A record that was asked for isn't there.
    Lost(u32),
    Ended(Result<Vec<Change>, String>),
}

#[derive(Default)]
pub(super) struct XEditing {
    job: Option<Receiver<Step>>,
    /// What it changed, each with whether to save it.
    found: Option<Vec<(Change, bool)>>,
    /// What was left out as it opened, said again once it is open.
    note: Option<String>,
    /// The plugins it has, in its order.
    open: Vec<String>,
    goer: Option<Goer>,
    lost: Option<Sender<Step>>,
    /// What the game's console asked for before it was open.
    wanted: Option<Go>,
}

impl XEditing {
    pub(super) fn asks(&self) -> bool {
        self.found.is_some()
    }
}

/// Starts the program with `args` as they are written: xEdit reads quotes its own way.
fn start(program: &Path, args: &str) -> std::io::Result<std::process::Child> {
    let mut command = std::process::Command::new(program);
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut command, args);
    #[cfg(not(windows))]
    command.args(tools::split_args(args));
    command.spawn()
}

impl App {
    pub(super) fn xedit_button(&mut self, ui: &mut egui::Ui) {
        let open = self.xediting.job.is_some();
        let tip = "Opens xEdit with every plugin that is on, in this order. It works on copies: when you close it, you pick what to save.";
        let button = ui.add_enabled(!open && self.mods.is_some(), theme::button(theme::Kind::Regular, RichText::new("xEdit…").small()));
        if button.on_hover_text(tip).on_disabled_hover_text("xEdit is open. Close it to save what you changed.").clicked() {
            self.open_xedit(ui.ctx(), None);
        }
    }

    /// Starts xEdit: the tool at `index`, or the first in the Tools list, or one to be picked.
    pub(super) fn open_xedit(&mut self, ctx: &egui::Context, index: Option<usize>) {
        if self.xediting.job.is_some() {
            self.message = Some(("xEdit is open already. Close it to save what you changed.".into(), false));
            return;
        }
        let (Some(home), Some(game)) = (self.home.clone(), self.game()) else { return };
        let dir = home.root.join(xedit::DIR);
        // From a time that the launcher was closed first. What xEdit saves next would be missed.
        if xedit::in_use(&dir) {
            self.message = Some(("xEdit is still open from before. Save there, close it, then press xEdit here again.".into(), false));
            return;
        }
        if self.ask_about(xedit::changes(&dir)) {
            return;
        }
        let root = Some(game.root.as_path());
        let is_here = |t: &Tool| Some(tools::resolved_path(&t.path, root)).filter(|p| xedit::is_xedit(p) && p.is_file());
        let known = index.map_or_else(|| self.tools.iter().find_map(|t| Some((is_here(t)?, t.args.clone()))), |i| self.tools.get(i).and_then(|t| Some((is_here(t)?, t.args.clone()))));
        let (program, own) = match known {
            Some(known) => known,
            None => {
                let Some(path) = pick_file("Where is xEdit? Pick FNVEdit.exe or xFOEdit.exe") else { return };
                if !xedit::is_xedit(&path) {
                    self.message = Some(("That isn't xEdit for New Vegas. It's called FNVEdit.exe or xFOEdit.exe.".into(), true));
                    return;
                }
                self.tool_name = "xEdit".into();
                self.add_tool(&path);
                (path, String::new())
            }
        };
        let (items, unread): (Vec<Item>, Vec<Item>) = self.plugins_on(&home, &game).into_iter().partition(|i| xedit::in_code_page(&i.name).is_some());
        let items = xedit::with_masters(items);
        let dropped = xedit::own_arguments(&own).1;
        if let Err(e) = guard_write(&dir, Some(&game)) {
            self.message = Some((e.to_string(), true));
            return;
        }
        self.xediting.open = items.iter().map(|i| i.name.clone()).collect();
        let (tx, rx) = channel();
        let lost = tx.clone();
        let (ctx, ini, count) = (ctx.clone(), game.root.join("Fallout_default.ini"), items.len());
        std::thread::spawn(move || {
            let run = || {
                xedit::prepare(&dir, &items, &ini)?;
                let mut child = start(&program, &xedit::arguments(&program, &dir, &own)).map_err(|e| format!("{}: {e}", program.display()))?;
                let _ = tx.send(Step::Open(child.id()));
                ctx.request_repaint();
                child.wait().map_err(|e| e.to_string())?;
                Ok(xedit::changes(&dir))
            };
            let _ = tx.send(Step::Ended(run()));
            ctx.request_repaint();
        });
        self.xediting.job = Some(rx);
        self.xediting.lost = Some(lost);
        let mut said = format!("Opening xEdit with {count} plugins…");
        if !dropped.is_empty() {
            said += &format!(" Left out of its arguments: {}. The launcher sets the folders and the game itself.", dropped.join(" "));
        }
        if !unread.is_empty() {
            let names: Vec<&str> = unread.iter().map(|i| i.name.as_str()).collect();
            said += &format!(" Left out, because xEdit can't read their names on this PC: {}.", names.join(", "));
        }
        self.xediting.note = (!dropped.is_empty() || !unread.is_empty()).then(|| said.clone());
        self.message = Some((said, false));
    }

    /// Every plugin that is on, in order, with the file the game reads.
    fn plugins_on(&self, home: &EngineHome, game: &GameInstall) -> Vec<Item> {
        let mods = home.mods();
        let files = master_sources(Some(&mods), &self.mod_rows, &data_plugin_files(&game.data));
        // The game loads its own first whatever the list says (`fnv_install::plugins`).
        let first = "FalloutNV.esm";
        let entries = self.mods.iter().flat_map(|l| &l.entries).filter(|e| e.active).map(|e| e.name.as_str()).filter(|n| !n.eq_ignore_ascii_case(first));
        std::iter::once(first)
            .chain(entries)
            .filter_map(|name| {
                let from = files.get(&name.to_ascii_lowercase())?.clone();
                let owner = from.strip_prefix(&mods).ok().and_then(|p| p.components().next()).map_or(String::new(), |c| c.as_os_str().to_string_lossy().into_owned());
                let name = from.file_name()?.to_string_lossy().into_owned();
                Some(Item { name, from, owner })
            })
            .collect()
    }

    /// Opens the box when there is something in `found`.
    fn ask_about(&mut self, found: Vec<Change>) -> bool {
        self.box_error = None;
        self.xediting.found = (!found.is_empty()).then(|| found.into_iter().map(|c| { let on = c.kind != Kind::Unfinished; (c, on) }).collect());
        self.xediting.found.is_some()
    }

    pub(super) fn poll_xedit(&mut self, ctx: &egui::Context) {
        let Some(step) = self.xediting.job.as_ref().and_then(|rx| match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Ok(step) => Some(step),
            Err(_) => Some(Step::Ended(Err("The launcher lost track of xEdit. When xEdit is closed, press xEdit here again to save what you changed.".into()))),
        }) else {
            return;
        };
        match step {
            Step::Lost(id) => self.message = Some((format!("xEdit couldn't find {id:08X}. Its plugin may be off, or a question is open in xEdit."), true)),
            Step::Open(pid) => {
                if let Some(tx) = self.xediting.lost.clone() {
                    let ctx = ctx.clone();
                    self.xediting.goer = Some(Goer::start(pid, move |id| {
                        let _ = tx.send(Step::Lost(id));
                        ctx.request_repaint();
                    }));
                }
                let note = self.xediting.note.take().map(|n| n.replacen("Opening xEdit with", " Opened with", 1).replacen('…', ".", 1)).unwrap_or_default();
                let goes = if self.xediting.wanted.is_some() { " Close the message it starts with, and it goes to what you clicked in the game." } else { "" };
                self.message = Some((format!("xEdit is open.{goes} When you close it, you pick what to save.{note}"), false));
            }
            Step::Ended(result) => {
                (self.xediting.job, self.xediting.goer, self.xediting.lost) = (None, None, None);
                match result {
                    Err(e) => self.message = Some((e, true)),
                    Ok(found) => {
                        if self.ask_about(found) {
                            // The question is behind other windows otherwise, the game's too.
                            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        } else {
                            self.clear_xedit();
                            self.message = Some(("xEdit closed. Nothing was changed.".into(), false));
                        }
                    }
                }
            }
        }
    }

    /// What `xedit` in the game's console asked for: xEdit is opened for it, or goes there.
    pub(super) fn poll_xedit_go(&mut self, ctx: &egui::Context) {
        if let Some(go) = self.home.as_ref().and_then(|h| xedit_go::take(&h.root)) {
            self.xediting.wanted = Some(go);
            if self.xediting.job.is_none() {
                self.page = Page::Mods;
                self.compare = None;
                self.open_xedit(ctx, None);
                if self.xediting.job.is_none() {
                    // Why not is in the message, and maybe a box that asks something first.
                    self.xediting.wanted = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            }
        }
        if self.xediting.goer.is_none() {
            return;
        }
        let Some(go) = self.xediting.wanted.take() else { return };
        match (xedit_go::in_list(&go, &self.xediting.open), &self.xediting.goer) {
            (Some(id), Some(goer)) => goer.go(id),
            _ => self.message = Some((format!("{} isn't open in xEdit, so it can't go to {:06X} there.", go.plugin, go.number), true)),
        }
    }

    fn clear_xedit(&self) {
        if let Some(home) = &self.home {
            let _ = xedit::clear(&home.root.join(xedit::DIR));
        }
    }

    pub(super) fn xedit_box(&mut self, ctx: &egui::Context) {
        let Some(mut found) = self.xediting.found.take() else { return };
        let (mut save, mut later) = (false, false);
        let picked = found.iter().filter(|(_, on)| *on).count();
        let escape = ask_box(ctx, "box-xedit", "Save what you changed in xEdit?", 520.0, |ui| {
            ui.add(egui::Label::new("Nothing has changed in your mods yet. Untick what you don't want.").wrap());
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                for (change, on) in &mut found {
                    if change.kind == Kind::Unfinished {
                        ui.label(RichText::new(&change.file).strong());
                    } else {
                        ui.checkbox(on, RichText::new(&change.file).strong());
                    }
                    let said = match &change.kind {
                        Kind::Back(item, false) => format!("Updates {}.", item.owner),
                        Kind::Back(item, true) => format!("Updates {}. The one there also changed while xEdit was open, and yours replaces it.", item.owner),
                        Kind::OfGame => "Game file. Saved as a new mod, and the original stays as it is.".to_string(),
                        Kind::New => "New plugin. Added to your list, turned on.".to_string(),
                        Kind::Other => "New file. Saved in a mod called xEdit output, with the date.".to_string(),
                        Kind::Unfinished => "xEdit stopped before it finished this save. It goes to the not saved folder, in case it's the only copy of your work.".to_string(),
                    };
                    ui.indent(&change.file, |ui| ui.add(egui::Label::new(small(said)).wrap()));
                    ui.add_space(4.0);
                }
            });
            ui.add_space(4.0);
            ui.add(egui::Label::new(small("Old versions go to the backups folder, and what you untick goes to the not saved folder. Both are in the xedit folder, beside your settings.")).wrap());
            let wait = self.wait_for_game(ui);
            self.box_error_line(ui);
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                later = ui.add(theme::button(theme::Kind::Regular, "Not now")).on_hover_text("You're asked again the next time you press xEdit.").clicked();
                let words = match picked {
                    0 if found.iter().all(|(c, _)| c.kind == Kind::Unfinished) => "OK".to_string(),
                    0 => "Don't save any".to_string(),
                    1 => "Save 1 file".to_string(),
                    n => format!("Save {n} files"),
                };
                save = ui.add_enabled(!wait, gold_button(&words, !wait)).clicked();
            });
        });
        if save {
            match self.save_xedit(&mut found) {
                Ok(said) => {
                    self.box_error = None;
                    self.message = Some((said, false));
                    return;
                }
                Err(e) => self.box_error = Some(e),
            }
        } else if later || escape {
            return;
        }
        self.xediting.found = Some(found);
    }

    /// Saves what is ticked and puts the rest aside. What is done leaves `found`, so after an error a
    /// second press goes on from there.
    fn save_xedit(&mut self, found: &mut Vec<(Change, bool)>) -> Result<String, String> {
        if self.running() {
            return Err("The game is running: close it first.".into());
        }
        let Some(home) = self.home.clone() else { return Ok(String::new()) };
        let (dir, stamp) = (home.root.join(xedit::DIR), backup_stamp());
        let mut saved = Vec::new();
        let mut done = Ok(());
        while let Some((change, on)) = found.first() {
            done = if *on { self.save_one(&home, &dir, change, &stamp) } else { xedit::put_aside(&dir, change, &stamp).and_then(|()| xedit::dealt(&dir, change, None)) };
            if done.is_err() {
                break;
            }
            let (change, on) = found.remove(0);
            if on {
                saved.push(change.file);
            }
        }
        self.adopt_new_plugins();
        self.plugins_changed();
        done?;
        self.clear_xedit();
        Ok(match saved.as_slice() {
            [] => "No files saved. They are in the not saved folder, in the xedit folder beside your settings.".into(),
            [one] => format!("Saved {one} from xEdit."),
            all => format!("Saved {} files from xEdit.", all.len()),
        })
    }

    fn save_one(&mut self, home: &EngineHome, dir: &Path, change: &Change, stamp: &str) -> Result<(), String> {
        let stem = Path::new(&change.file).file_stem().map_or_else(|| "xEdit".into(), |s| s.to_string_lossy().into_owned());
        let (owner, to) = match &change.kind {
            Kind::Back(item, _) => (item.owner.clone(), item.from.clone()),
            kind => {
                let owner = match kind {
                    Kind::OfGame => self.free_mod_name(home, &format!("{stem} - edited")),
                    Kind::Other => format!("xEdit output {stamp}"),
                    _ => self.free_mod_name(home, &stem),
                };
                let to = home.mods().join(&owner).join(&change.file);
                (owner, to)
            }
        };
        guard_write(&to, self.game().as_ref()).map_err(|e| e.to_string())?;
        xedit::keep(dir, change, &to, &dir.join("backups").join(stamp).join(&owner).join(&change.file))?;
        xedit::dealt(dir, change, Some(&Item { name: change.file.clone(), from: to, owner: owner.clone() }))?;
        self.log_mod(&format!("saved {} from xEdit into {owner}", change.file));
        if !matches!(change.kind, Kind::Back(..)) && !self.mod_rows.iter().any(|r| r.name == owner) {
            self.mod_rows.push(ModRow::module(owner, true));
        }
        Ok(())
    }
}
