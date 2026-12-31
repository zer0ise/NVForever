//! xPatch: the box that shows what no order can keep, asks where two mods want different things,
//! and writes a patch (`crate::xpatch`): one for a pair, one for everything, or into a patch the
//! player has.

use super::ask_boxes::{ask_box, small};
use super::config::Area;
use super::*;
use crate::edits::{self, Edit};
use crate::plugin_facts;
use crate::values::Source;
use crate::xpatch::{self, Loaded, Made, Picks, Plan, Target};

/// The name of the patch for everything.
const ALL: &str = "xPatch.esp";

/// What the patch is for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum For {
    #[default]
    All,
    Pair(usize, usize),
}

struct Open {
    reading: Option<Receiver<Result<Loaded, String>>>,
    loaded: Option<Loaded>,
    plan: Option<Plan>,
    /// Plugins that mend the game itself, by their places.
    fixes: HashSet<usize>,
    /// The names in `loaded`'s order, for `fixes` once it is there.
    fix_names: HashSet<String>,
    /// The patches the player keeps last, and so what may be written into.
    mine: Vec<String>,
    what: For,
    /// A patch of the player's to add to. None: one of its own.
    into: Option<String>,
    /// The pair whose values are listed.
    shown: Option<(usize, usize)>,
    said: Option<(String, bool)>,
}

#[derive(Default)]
pub(super) struct XPatching {
    open: Option<Open>,
    pub(super) picks: Option<Picks>,
}

impl XPatching {
    pub(super) fn asks(&self) -> bool {
        self.open.is_some()
    }
}

fn many(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

fn wrapped(ui: &mut egui::Ui, text: RichText) {
    ui.add(egui::Label::new(text).wrap());
}

fn stem(name: &str) -> &str {
    Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name)
}

/// The kinds that are left alone, in words.
fn left_word(kind: &str, n: usize) -> String {
    match kind {
        "LAND" => format!("{} of landscape", many(n, "piece")),
        "NAVM" => many(n, "path"),
        "SCPT" => many(n, "script"),
        "QUST" => many(n, "quest"),
        "DIAL" | "INFO" => many(n, "line") + " of dialogue",
        "TERM" => many(n, "terminal"),
        "WRLD" => many(n, "world"),
        other => many(n, other),
    }
}

/// A button that stays pressed while it is `on`.
fn pressed<'a>(on: bool, text: &str) -> theme::ThemedButton<'a> {
    let words = RichText::new(text).small();
    if on { theme::selectable(theme::Kind::Regular, true, words) } else { theme::button(theme::Kind::Regular, words) }
}

/// The file of a patch for two plugins.
fn pair_file(a: &str, b: &str) -> String {
    format!("xPatch - {} + {}.esp", stem(b), stem(a))
}

/// Which plugins at the end of the list are patches of the player's: those that are anchored, or
/// without anchors the last ones. `patch`: whether a plugin is about other mods.
fn own_patches(names: &[String], anchored: &dyn Fn(&str) -> bool, patch: &dyn Fn(&str) -> bool) -> Vec<String> {
    let any = names.iter().any(|n| anchored(n));
    let last = names.iter().rev().take_while(|n| patch(n) && (!any || anchored(n))).count();
    names[names.len() - last..].to_vec()
}

impl App {
    pub(super) fn xpatch_button(&mut self, ui: &mut egui::Ui) {
        let tip = "Makes a patch for what order can't fix: two mods that each change something the other puts back. It asks where they want different things. Your mods aren't changed.";
        if ui.add_enabled(self.mods.is_some(), theme::button(theme::Kind::Regular, RichText::new("xPatch…").small())).on_hover_text(tip).clicked() {
            self.open_xpatch(None);
        }
    }

    pub(super) fn picks(&mut self) -> &mut Picks {
        let home = self.home.as_ref().map(|h| h.root.join(xpatch::PICKS));
        self.xpatching.picks.get_or_insert_with(|| Picks::read(&home.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()))
    }

    pub(super) fn keep_picks(&mut self) -> Result<(), String> {
        let text = self.picks().text();
        let path = self.home.as_ref().ok_or("There is no home folder to keep them in.")?.root.join(xpatch::PICKS);
        guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string())?;
        write_whole(&path, text.as_bytes()).map_err(|e| e.to_string())
    }

    /// The plugins that are on and there, with their files, in the load order.
    fn patch_list(&mut self) -> Vec<Source> {
        self.ensure_master_checks();
        let mods = self.home.as_ref().map(|h| h.mods());
        let paths = master_sources(mods.as_deref(), &self.mod_rows, &self.data_plugins);
        let on = self.mods.iter().flat_map(|l| &l.entries).filter(|e| e.active).map(|e| e.name.to_ascii_lowercase());
        // The game's own first, then the masters, whatever the list says.
        let mut all: Vec<Source> = on.filter_map(|name| Some(Source { path: paths.get(&name)?.clone(), own: plugins::is_base_game_plugin(&name), last: false, name })).collect();
        all.sort_by_key(|s| if s.name == "falloutnv.esm" { 0 } else if s.own { 1 } else if s.name.ends_with(".esm") { 2 } else { 3 });
        all
    }

    /// Opens the box. `into`: a patch of the player's to add to.
    pub(super) fn open_xpatch(&mut self, into: Option<String>) {
        let Some(home) = self.home.clone() else { return };
        let made = xpatch::read_made(&home.root);
        // What was made here whole is made anew: it says nothing about the mods.
        let all: Vec<Source> = self.patch_list().into_iter().filter(|s| !made.get(&s.name).is_some_and(|m| m.whole)).collect();
        let names: Vec<String> = all.iter().map(|s| s.name.clone()).collect();
        let kinds: HashMap<&str, Option<&'static str>> = all.iter().filter(|s| !s.own).map(|s| (s.name.as_str(), plugin_facts::read(&s.path).and_then(|f| f.kind()))).collect();
        let mine = own_patches(&names, &|n| self.plugin_pins.anchored(n), &|n| kinds.get(n).is_some_and(|k| *k == Some("patch")));
        let into = into.filter(|t| mine.contains(t));
        let end = match &into {
            Some(t) => names.iter().position(|n| n == t).unwrap_or(names.len()),
            None => names.len() - mine.len(),
        };
        let (list, after) = (all[..end].to_vec(), all[end + usize::from(into.is_some())..].to_vec());
        let tagged = |n: &str| self.plugin_home.get(n).and_then(|m| self.mod_tags.get(&m.to_ascii_lowercase())).is_some_and(|t| t.iter().any(|t| t.eq_ignore_ascii_case("fixes")));
        let fix_names = names.iter().filter(|n| kinds.get(n.as_str()).is_some_and(|k| *k == Some("fixes")) || tagged(n)).cloned().collect();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(xpatch::load(list, &after));
        });
        self.box_error = None;
        self.xpatching.open = Some(Open { reading: Some(rx), loaded: None, plan: None, fixes: HashSet::new(), fix_names, mine, what: For::All, into, shown: None, said: None });
    }

    fn xpatch_plan(&mut self, open: &mut Open) {
        let (beats, picks) = (self.beats().clone(), self.picks().clone());
        if let Some(loaded) = &open.loaded {
            open.plan = Some(loaded.plan(&beats, &picks, &open.fixes));
        }
    }

    pub(super) fn xpatch_box(&mut self, ctx: &egui::Context) {
        let Some(mut open) = self.xpatching.open.take() else { return };
        if let Some(rx) = &open.reading {
            match rx.try_recv() {
                Ok(Ok(loaded)) => {
                    open.fixes = (0..).map_while(|i| Some(loaded.plugin(i)).filter(|n| !n.is_empty()).map(|n| (i, n))).filter(|(_, n)| open.fix_names.contains(*n)).map(|(i, _)| i).collect();
                    open.loaded = Some(loaded);
                    open.reading = None;
                }
                Ok(Err(e)) => (open.said, open.reading) = (Some((e, true)), None),
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(50)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => (open.said, open.reading) = (Some(("Your plugins could not be read.".into(), true)), None),
            }
        }
        // Again after each answer, here or in Config.
        if open.plan.is_none() && open.loaded.is_some() {
            self.xpatch_plan(&mut open);
        }
        let (mut close, mut write, mut config, mut target) = (false, false, false, None);
        let title = if open.shown.is_some() { "xPatch: value by value" } else { "Make a patch for what order can't fix?" };
        let escape = ask_box(ctx, "box-xpatch", title, 700.0, |ui| {
            let (Some(loaded), Some(plan)) = (&open.loaded, &open.plan) else {
                if open.reading.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Comparing what your plugins change…");
                    });
                }
                if let Some((said, bad)) = &open.said {
                    wrapped(ui, RichText::new(said).color(if *bad { theme::p().bad } else { theme::p().good }));
                }
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = ui.add(theme::button(theme::Kind::Regular, "Close")).clicked());
                return;
            };
            let tall = (fit_to_screen(ctx).y - 520.0).clamp(150.0, 420.0);
            if let Some(pair) = open.shown {
                if self.xpatch_values(ui, loaded, plan, pair, tall + 170.0) {
                    open.shown = None;
                }
                self.box_error_line(ui);
                return;
            }
            let c = &plan.counts;
            wrapped(ui, RichText::new("Some changes are lost whichever way round two plugins go. A patch below them has both. Your mods stay as they are."));
            ui.add_space(6.0);
            ui.label(RichText::new("Settled without asking").strong());
            for (n, words) in [
                (c.back, "that only one mod changed, and a later one put back"),
                (c.lists, "of several mods put together"),
                (c.numbers, "where two mods changed different numbers"),
                (c.answered, "settled by your answers and rules"),
            ] {
                if n > 0 {
                    let what = if words.starts_with("of") { "list" } else if words.starts_with("where") { "field" } else { "value" };
                    ui.label(small(format!("{} {words}", many(n, what))));
                }
            }
            if !plan.left.is_empty() {
                let left: Vec<String> = plan.left.iter().map(|(k, n)| left_word(k, *n)).collect();
                wrapped(ui, small(format!("Left alone, because it can't be mixed: {}. The lower mod's is used, as now.", left.join(", "))));
            }
            if loaded.covered > 0 {
                wrapped(ui, small(format!("{} your own patches below it have. Those stay yours.", many(loaded.covered, "record"))));
            }
            if loaded.unread > 0 {
                wrapped(ui, small(format!("{} could not be read, and stay as they are.", many(loaded.unread, "record"))));
            }
            ui.add_space(8.0);
            // The questions, by the two mods they are between.
            let mut pairs: BTreeMap<(usize, usize), (usize, usize, [usize; 2])> = BTreeMap::new();
            for q in &plan.questions {
                let (a, b) = (q.who[q.who.len() - 2], q.who[q.who.len() - 1]);
                let at = pairs.entry((a, b)).or_default();
                at.0 += 1;
                at.1 += usize::from(q.answered);
                at.2[0] += usize::from(q.who[q.now] == a);
                at.2[1] += usize::from(q.who[q.now] == b);
            }
            let open_ones: usize = pairs.values().map(|p| p.0 - p.1).sum();
            ui.label(RichText::new(if plan.questions.is_empty() { "No two mods want different things".to_string() } else { format!("{} to decide, in {}", many(plan.questions.len(), "value"), many(pairs.len(), "pair")) }).strong());
            if !pairs.is_empty() {
                wrapped(ui, small(if open_ones == 0 { "All answered.".to_string() } else { "Click the mod that wins, or look at each value. What you don't answer stays as your load order has it: the one on the right wins.".to_string() }));
                let mut rows: Vec<_> = pairs.into_iter().collect();
                rows.sort_by_key(|(p, (n, done, _))| (n == done, std::cmp::Reverse(*n), *p));
                egui::ScrollArea::vertical().id_salt("xpatch-pairs").max_height(tall).auto_shrink([false, true]).show(ui, |ui| {
                    for ((a, b), (n, done, wins)) in rows {
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add(table::small_button("Look…")).on_hover_text("Shows each value, so you can pick one by one.").clicked() {
                                    open.shown = Some((a, b));
                                }
                                if ui.add(pressed(open.what == For::Pair(a, b), "Only this pair")).on_hover_text("Makes a small patch for these two alone. Turn it off with either mod.").clicked() {
                                    open.what = if open.what == For::Pair(a, b) { For::All } else { For::Pair(a, b) };
                                }
                                let state = if done == n { "answered".to_string() } else if done == 0 { many(n, "value") } else { format!("{} left", n - done) };
                                ui.label(RichText::new(state).small().color(if done == n { theme::p().good } else { theme::p().weak }));
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    let half = (ui.available_width() / 2.0 - 8.0).max(60.0);
                                    for (i, x, other) in [(0, a, b), (1, b, a)] {
                                        let file = loaded.file(x);
                                        let all = wins[i] == n && done == n;
                                        let button = pressed(all, stem(&file));
                                        let room = Vec2::new(half, ui.available_height());
                                        let hit = ui.allocate_ui_with_layout(room, Layout::left_to_right(Align::Center), |ui| {
                                            ui.set_min_width(half);
                                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                            ui.add(button)
                                        }).inner;
                                        if hit.on_hover_text(format!("{file} wins over {} wherever they differ. It's kept under Your answers in Config, and Sort goes by it too.", loaded.file(other))).clicked() {
                                            target = Some((file, loaded.file(other)));
                                        }
                                    }
                                });
                            });
                        });
                    }
                });
            }
            ui.add_space(8.0);
            let only = match open.what { For::All => None, For::Pair(a, b) => Some((a, b)) };
            let n = plan.records(loaded, only);
            let own = match open.what { For::All => ALL.to_string(), For::Pair(a, b) => pair_file(&loaded.file(a), &loaded.file(b)) };
            ui.horizontal_wrapped(|ui| {
                ui.label(match open.what { For::All => "Everything".to_string(), For::Pair(..) => "Only that pair".to_string() });
                ui.label("goes into");
                let shown = open.into.clone().map_or(own.clone(), |t| self.shown_name(&t));
                egui::ComboBox::from_id_salt("xpatch-into").width(300.0).selected_text(shown).truncate().show_ui(ui, |ui| {
                    if ui.add(theme::selectable(theme::Kind::Regular, open.into.is_none(), format!("{own} (a patch of its own)"))).clicked() {
                        config |= open.into.take().is_some();
                    }
                    for t in &open.mine {
                        if ui.add(theme::selectable(theme::Kind::Regular, open.into.as_ref() == Some(t), format!("{} (yours, only added to)", self.shown_name(t)))).clicked() && open.into.as_ref() != Some(t) {
                            open.into = Some(t.clone());
                            config = true;
                        }
                    }
                });
                // The patch's place decides what it builds on: read again.
                if std::mem::take(&mut config) {
                    write = true;
                    close = true;
                }
            });
            let place = if open.into.is_some() { "What you have in it stays as it is. The version from before is kept, and Put back in xFix undoes it." } else if open.mine.is_empty() { "It goes last in your load order. Press xPatch again after you change your mods: it's made anew, and your answers are kept." } else { "It goes just above your own patches, which keep the last word. Press xPatch again after you change your mods: it's made anew, and your answers are kept." };
            wrapped(ui, small(place));
            if let Some((said, bad)) = &open.said {
                wrapped(ui, RichText::new(said).small().color(if *bad { theme::p().bad } else { theme::p().good }));
            }
            let wait = self.wait_for_game(ui);
            self.box_error_line(ui);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let answers = ui.add(theme::button(theme::Kind::Regular, "Config…")).on_hover_text("Your answers and rules. Sort uses the same ones.").clicked();
                if answers {
                    self.open_config(Area::Sorting);
                    open.plan = None;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close |= ui.add(theme::button(theme::Kind::Regular, "Close")).clicked();
                    let ready = n > 0 && !wait && !close;
                    let words = if n == 0 { "Nothing to patch".to_string() } else { format!("Write {}", many(n, "record")) };
                    write |= ui.add_enabled(ready, gold_button(&words, ready)).clicked();
                });
            });
        });
        // Another place: everything is read for it.
        if write && close {
            let (into, what) = (open.into.clone(), open.what);
            self.open_xpatch(into);
            if let Some(o) = &mut self.xpatching.open {
                // The plugins' numbers can be others there.
                o.what = if matches!(what, For::All) { what } else { For::All };
            }
            return;
        }
        if let Some((winner, loser)) = target {
            self.beats().set(&winner, &loser);
            self.box_error = self.keep_beats().err();
            open.plan = None;
        }
        if self.xpatching.picks.is_none() {
            open.plan = None;
        }
        if write {
            match self.xpatch_write(&open) {
                Ok(said) => {
                    self.log_mod(&said);
                    self.message = Some((said, false));
                    return;
                }
                Err(e) => self.box_error = Some(e),
            }
        }
        if !(close || escape && open.shown.is_none()) {
            if escape {
                open.shown = None;
            }
            self.xpatching.open = Some(open);
        }
    }

    /// A plugin's name as the list writes it.
    fn shown_name(&self, lower: &str) -> String {
        self.mods.iter().flat_map(|l| &l.entries).find(|e| e.name.eq_ignore_ascii_case(lower)).map_or_else(|| lower.to_string(), |e| e.name.clone())
    }

    /// The values two mods want different things for, each with their buttons. True to go back.
    fn xpatch_values(&mut self, ui: &mut egui::Ui, loaded: &Loaded, plan: &Plan, pair: (usize, usize), tall: f32) -> bool {
        let mine: Vec<&xpatch::Question> = plan.questions.iter().filter(|q| (q.who[q.who.len() - 2], q.who[q.who.len() - 1]) == pair).collect();
        wrapped(ui, small("Click the one you want. The gold one is used. An answer here counts for that value alone, before any other."));
        ui.add_space(6.0);
        let mut pick = None;
        egui::ScrollArea::vertical().id_salt("xpatch-values").max_height(tall).auto_shrink([false, true]).show(ui, |ui| {
            for (n, q) in mine.iter().enumerate() {
                row_frame(theme::box_fill(ui, row_fill(n % 2 == 1)), Stroke::NONE).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&q.record).strong());
                        ui.label(small(&q.field));
                    });
                    for (i, (&who, wants)) in q.who.iter().zip(&q.wants).enumerate() {
                        let file = loaded.file(who);
                        let text = format!("{}: {wants}", stem(&file));
                        if ui.add(pressed(i == q.now, &text)).on_hover_text(&text).clicked() {
                            let (plugin, id) = loaded.place(q.key);
                            pick = Some(((plugin, id, q.part.clone()), file.to_lowercase()));
                        }
                    }
                });
            }
        });
        if let Some((what, winner)) = pick {
            self.picks().0.insert(what, winner);
            self.box_error = self.keep_picks().err();
            // The plan is made again: `picks` is read anew.
            self.xpatching.picks = None;
        }
        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(theme::button(theme::Kind::Regular, "Back")).clicked()).inner
    }

    fn xpatch_write(&mut self, open: &Open) -> Result<String, String> {
        if self.running() {
            return Err("The game is running. Close it first.".into());
        }
        let (Some(home), Some(loaded), Some(plan)) = (self.home.clone(), &open.loaded, &open.plan) else { return Err("There is nothing to write yet.".into()) };
        let only = match open.what { For::All => None, For::Pair(a, b) => Some((a, b)) };
        let mut made = xpatch::read_made(&home.root);
        let (file, about) = match (&open.into, open.what) {
            (Some(t), _) => (self.shown_name(t), String::new()),
            (None, For::All) => (ALL.to_string(), "Made by xPatch in the NVForever launcher, from the mods in this load order. Made anew each time.".to_string()),
            (None, For::Pair(a, b)) => (pair_file(&loaded.file(a), &loaded.file(b)), format!("Made by xPatch in the NVForever launcher, for {} and {}.", loaded.file(a), loaded.file(b))),
        };
        let key = file.to_lowercase();
        let paths = master_sources(Some(&home.mods()), &self.mod_rows, &self.data_plugins);
        let old = made.get(&key).filter(|m| home.mods().join(&m.owner).join(&file).is_file()).cloned();
        let owner = match (&open.into, &old) {
            (Some(t), _) => paths.get(t).and_then(|p| p.strip_prefix(home.mods()).ok()?.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned())).ok_or("That patch isn't in a mod, so it can't be changed here.")?,
            (None, Some(m)) => m.owner.clone(),
            // A plugin of that name from elsewhere is not to be written over.
            (None, None) if paths.contains_key(&key) => return Err(format!("You have another {file}, which wasn't made here. Rename it or turn its mod off.")),
            (None, None) => self.free_mod_name(&home, stem(&file)),
        };
        let path = open.into.as_ref().and_then(|t| paths.get(t).cloned()).unwrap_or_else(|| home.mods().join(&owner).join(&file));
        guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string())?;
        let before = match std::fs::read(&path) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let target = open.into.as_ref().and(before.as_deref()).map(|bytes| Target { bytes, made: old.as_ref() });
        let out = loaded.write(plan, only, target.as_ref(), &about)?;
        self.backup_first()?;
        let inside = path.strip_prefix(home.mods().join(&owner)).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        let what = format!("wrote {}", many(out.records.len(), "record"));
        edits::make(&home.root, Edit { id: backup_stamp(), by: "xPatch".into(), what, owner: owner.clone(), file: inside, fresh: false, undone: false }, before.as_deref(), &out.bytes)?;
        made.insert(key.clone(), Made { owner: owner.clone(), whole: open.into.is_none(), records: out.records.clone() });
        xpatch::write_made(&home.root, &made)?;
        if open.into.is_none() {
            if !self.mod_rows.iter().any(|r| r.name == owner) {
                self.mod_rows.push(ModRow::module(owner, true));
            }
            self.adopt_new_plugins();
            self.xpatch_place(&key, &open.mine);
        }
        self.plugins_changed();
        self.mods_dirty = true;
        self.apply_mods()?;
        let kept = if out.kept > 0 { format!(" {} you have in it already stay as they are.", many(out.kept, "record")) } else { String::new() };
        Ok(format!("Wrote {} into {file}, which builds on {} now.{kept}", many(out.records.len(), "record"), many(out.masters.len(), "plugin")))
    }

    /// Puts a new patch just above the player's own ones, or last, and holds it there when they are held.
    fn xpatch_place(&mut self, key: &str, mine: &[String]) {
        let Some(list) = &mut self.mods else { return };
        let Some(at) = list.entries.iter().position(|e| e.name.eq_ignore_ascii_case(key)) else { return };
        let mut entry = list.entries.remove(at);
        entry.active = true;
        let name = entry.name.clone();
        let to = list.entries.iter().position(|e| mine.iter().any(|m| e.name.eq_ignore_ascii_case(m))).unwrap_or(list.entries.len());
        list.entries.insert(to, entry);
        if self.plugin_pins.any_anchored() {
            self.plugin_pins.anchor_above(&name, mine);
        }
        self.pins_key = None;
        self.plugin_row_h.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_players_own_patches_are_the_last_ones_that_are_about_mods() {
        let names = ["a.esp", "weather.esp", "mine a.esp", "mine b.esp"].map(String::from);
        let patch = |n: &str| n.starts_with("mine");
        assert_eq!(own_patches(&names, &|n| n != "a.esp", &patch), names[2..]);
        // Without anchors, the last ones; with some, only those that are.
        assert_eq!(own_patches(&names, &|_| false, &patch), names[2..]);
        assert_eq!(own_patches(&names, &|n| n == "mine b.esp", &patch), names[3..]);
        assert!(own_patches(&names[..2], &|_| false, &patch).is_empty());
        assert_eq!(pair_file("CCSP2_5d.esp", "EVE FNV - ALL DLC.esp"), "xPatch - EVE FNV - ALL DLC + CCSP2_5d.esp");
    }
}
