//! Config: everything the player decided on a tab, in one box behind one button, with switches,
//! saved sets to swap between, and a way to run the tab's work again with them. Top Model has its
//! own (`compare/config.rs`), made from the same parts.

use super::ask_boxes::{ask_box, small, text_line};
use super::*;
use crate::beats::{self, Beats};
use crate::config_sets::{self as sets, Set};
use crate::plugin_pins;
use crate::sorter::{self, Rules, OTHER};
use crate::xpatch::{self, Picks};

/// The box's width, and how much of the screen's height stays free around what scrolls in it.
pub(super) const WIDTH: f32 = 620.0;
pub(super) const AROUND: f32 = 230.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Area {
    /// The mod list and the load order.
    Sorting,
    Conflicts,
}

impl Area {
    fn of_tab(tab: u8) -> Option<Area> {
        match tab {
            TAB_PLUGINS => Some(Area::Sorting),
            TAB_CONFLICTS => Some(Area::Conflicts),
            _ => None,
        }
    }

    /// Its folder of saved sets.
    fn kind(self) -> &'static str {
        match self {
            Area::Sorting => "sorting",
            Area::Conflicts => "conflicts",
        }
    }
}

#[derive(Default)]
pub(super) struct Config {
    open: Option<Area>,
    sets: Vec<(String, Set)>,
    /// The name being typed for a new set.
    name: String,
    /// The two being picked for a new answer.
    win: String,
    lose: String,
    said: Option<(String, bool)>,
}

impl Config {
    pub(super) fn asks(&self) -> bool {
        self.open.is_some()
    }
}

/// What a button beside a saved set does.
pub(super) enum SetAct {
    Use(String),
    Save(String),
    Delete(String),
    Export(String),
    Import,
}

/// The saved sets, each with its buttons, and a line to save what is chosen now as another.
pub(super) fn sets_part(ui: &mut egui::Ui, all: &[(String, Set)], now: &Set, name: &mut String, why_not: Option<&str>) -> Option<SetAct> {
    let mut act = None;
    let used = all.iter().find(|(_, set)| set == now).map(|(n, _)| n.as_str());
    let summary = used.map_or("What you have now isn't saved as a set.".to_string(), |n| format!("In use: {n}."));
    table::fold(ui, "config-sets", "Saved sets", summary, true, |ui| {
        ui.add(egui::Label::new(small("A set is everything chosen here, under a name. Swap to another one and back whenever you like.")).wrap());
        for (n, _) in all {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(table::small_button("Delete")).on_hover_text("Moves this set to the Recycle Bin. What you have now stays as it is.").clicked() {
                        act = Some(SetAct::Delete(n.clone()));
                    }
                    if ui.add(table::small_button("Export…")).on_hover_text("Saves this set as a file, to share or to keep.").clicked() {
                        act = Some(SetAct::Export(n.clone()));
                    }
                    let this = used == Some(n.as_str());
                    let off = if this { "You're using this one." } else { why_not.unwrap_or_default() };
                    if ui.add_enabled(!this && why_not.is_none(), table::small_button("Use")).on_disabled_hover_text(off).clicked() {
                        act = Some(SetAct::Use(n.clone()));
                    }
                    if this {
                        ui.label(RichText::new("In use").small().color(theme::p().good));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(n).truncate()));
                });
            });
        }
        ui.horizontal(|ui| {
            let enter = text_line(ui, "config-set-name", name, "Name for a new set", 230.0);
            let there = all.iter().any(|(n, _)| n.eq_ignore_ascii_case(name.trim()));
            let some = !name.trim().is_empty();
            let words = if there { "Replace" } else { "Save as a set" };
            if ui.add_enabled(some, table::small_button(words)).on_hover_text("Keeps what is chosen now under this name.").clicked() || (enter && some) {
                act = Some(SetAct::Save(name.trim().to_string()));
            }
            if ui.add(table::small_button("Import…")).on_hover_text("Adds a set that somebody else exported. Nothing changes until you press Use beside it.").clicked() {
                act = Some(SetAct::Import);
            }
        });
    });
    act
}

/// The box's last line: what happened, the button at the left when there is one, and Close.
pub(super) fn bottom(ui: &mut egui::Ui, said: Option<&(String, bool)>, again: Option<(&str, &str)>) -> (bool, bool) {
    if let Some((said, bad)) = said {
        ui.add_space(6.0);
        ui.add(egui::Label::new(RichText::new(said).small().color(if *bad { theme::p().bad } else { theme::p().good })).wrap());
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let again = again.is_some_and(|(words, tip)| ui.add(gold_button(words, true)).on_hover_text(tip).clicked());
        let close = ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(theme::button(theme::Kind::Regular, "Close")).clicked()).inner;
        (again, close)
    })
    .inner
}

/// A line with a button at its right end. True when it was pressed.
fn line(ui: &mut egui::Ui, button: &str, tip: &str, add: impl FnOnce(&mut egui::Ui)) -> bool {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let hit = ui.add(table::small_button(button)).on_hover_text(tip).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), add);
            hit
        })
        .inner
    })
    .inner
}

impl App {
    /// At the right end of the line it is added to, or of the next one when this one is full.
    pub(super) fn config_button(&mut self, ui: &mut egui::Ui) {
        let Some(area) = Area::of_tab(self.right_tab) else { return };
        let width = table::buttons_width(ui, &["Config…"]);
        if ui.available_size_before_wrap().x < width {
            ui.end_row();
        }
        let tip = match area {
            Area::Sorting => "How Sort decides, your own answers, and what you hold in place. Save them as a set, swap sets, and sort again.",
            Area::Conflicts => "The conflicts you acknowledged. Bring them back, or swap between saved sets.",
        };
        let room = Vec2::new(ui.available_size_before_wrap().x, ui.spacing().interact_size.y);
        let hit = ui.allocate_ui_with_layout(room, Layout::right_to_left(Align::Center), |ui| ui.add(table::small_button("Config…")).on_hover_text(tip).clicked());
        if hit.inner {
            self.open_config(area);
        }
    }

    pub(super) fn open_config(&mut self, area: Area) {
        self.config = Config { open: Some(area), ..Config::default() };
        self.config_sets(area);
        // The first time: what was decided until now is a set too, so there is a way back to it.
        if self.config.sets.is_empty() {
            let now = self.config_now(area);
            if let Some(Err(e)) = self.home.as_ref().map(|h| sets::save(&h.root, area.kind(), sets::FIRST, &now)) {
                self.config.said = Some((e, true));
            }
            self.config_sets(area);
        }
    }

    fn config_sets(&mut self, area: Area) {
        self.config.sets = self.home.as_ref().map(|h| sets::list(&h.root, area.kind())).unwrap_or_default();
    }

    pub(super) fn beats(&mut self) -> &mut Beats {
        let home = self.home.as_ref().map(|h| h.root.join(beats::FILE));
        self.sorting.beats.get_or_insert_with(|| Beats::read(&home.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()))
    }

    pub(super) fn keep_beats(&mut self) -> Result<(), String> {
        let text = self.beats().text();
        let path = self.home.as_ref().ok_or("There is no home folder to keep them in.")?.root.join(beats::FILE);
        guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string())?;
        write_whole(&path, text.as_bytes()).map_err(|e| e.to_string())
    }

    /// What is decided now, as a set has it.
    fn config_now(&mut self, area: Area) -> Set {
        match area {
            Area::Sorting => {
                let locked: String = self.mod_rows.iter().filter(|r| r.locked && !r.separator).map(|r| format!("{}\n", r.name)).collect();
                let (rules, beats, picks) = (self.sort_rules().text(), self.beats().text(), self.picks().text());
                [(sorter::FILE, rules), (beats::FILE, beats), (xpatch::PICKS, picks), (plugin_pins::FILE, self.plugin_pins.text()), (HOME_LOCKS, locked)].map(|(f, t)| (f.to_string(), t)).into()
            }
            Area::Conflicts => [self.acks_now()].into(),
        }
    }

    /// Puts a set in the place of what is decided now.
    fn config_use(&mut self, area: Area, name: &str) -> Result<String, String> {
        let set = self.config.sets.iter().find(|(n, _)| n == name).map(|(_, s)| s.clone()).ok_or("That set is gone.")?;
        let text = |file: &str| set.get(file).map(String::as_str).unwrap_or_default();
        if area == Area::Conflicts {
            for text in set.values() {
                self.acks_from(text)?;
            }
            return Ok(format!("Using {name}."));
        }
        // Locks move plugins at once.
        self.backup_first()?;
        self.keep_sort_rules(Rules::read(text(sorter::FILE)))?;
        *self.beats() = Beats::read(text(beats::FILE));
        self.keep_beats()?;
        *self.picks() = Picks::read(text(xpatch::PICKS));
        self.keep_picks()?;
        self.plugin_pins = Pins::read(text(plugin_pins::FILE));
        self.pins_key = None;
        let locked: HashSet<&str> = text(HOME_LOCKS).lines().collect();
        for row in self.mod_rows.iter_mut().filter(|r| !r.separator) {
            row.locked = locked.contains(row.name.as_str());
        }
        self.mods_dirty = true;
        self.log_mod(&format!("used the config set {name}"));
        Ok(format!("Using {name}. Rerun Sort puts your lists in order with it."))
    }

    fn config_act(&mut self, area: Area, act: SetAct) {
        let done = match act {
            SetAct::Use(name) => self.config_use(area, &name),
            SetAct::Save(name) => {
                let now = self.config_now(area);
                self.save_set(area.kind(), &name, &now).inspect(|_| self.config.name.clear())
            }
            SetAct::Delete(name) => self.drop_set(area.kind(), &name),
            SetAct::Export(name) => self.export_set(&self.config.sets, &name),
            SetAct::Import => {
                let now = self.config_now(area);
                self.import_set(area.kind(), &now)
            }
        };
        self.config.said = Some(done.map_or_else(|e| (e, true), |said| (said, false))).filter(|(said, _)| !said.is_empty());
        self.config_sets(area);
    }

    pub(super) fn save_set(&self, kind: &str, name: &str, set: &Set) -> Result<String, String> {
        let name = Self::one_name(name)?;
        let home = self.home.as_ref().ok_or("There is no home folder to keep it in.")?;
        guard_write(&home.root, self.game().as_ref()).map_err(|e| e.to_string())?;
        sets::save(&home.root, kind, &name, set).map(|()| format!("Saved as {name}."))
    }

    /// Saves a set where the player says. Nothing is said when no place was picked.
    pub(super) fn export_set(&self, all: &[(String, Set)], name: &str) -> Result<String, String> {
        let set = all.iter().find(|(n, _)| n == name).map(|(_, s)| s).ok_or("That set is gone.")?;
        let Some(path) = save_file("Export this set", &format!("{name}.json")) else { return Ok(String::new()) };
        guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string())?;
        let text = serde_json::to_vec_pretty(set).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map(|()| format!("Exported to {}.", path.display())).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Adds somebody's set under its file's name. `like`: a set of the same tab, for what may be in it.
    pub(super) fn import_set(&self, kind: &str, like: &Set) -> Result<String, String> {
        let Some(path) = pick_file("Pick a set that was exported from Config") else { return Ok(String::new()) };
        let set = sets::read_file(&path, like)?;
        let home = self.home.as_ref().ok_or("There is no home folder to keep it in.")?;
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let taken: Vec<String> = sets::list(&home.root, kind).into_iter().map(|(n, _)| n.to_lowercase()).collect();
        let name = (1..).map(|n| if n == 1 { stem.clone() } else { format!("{stem} {n}") }).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or(stem);
        self.save_set(kind, &name, &set).map(|_| format!("Imported {name}. Press Use beside it to try it."))
    }

    pub(super) fn drop_set(&self, kind: &str, name: &str) -> Result<String, String> {
        let home = self.home.as_ref().ok_or("There is no home folder.")?;
        trash::delete(sets::path(&home.root, kind, name)).map(|()| format!("Moved {name} to the Recycle Bin.")).map_err(|e| format!("{name} could not be moved to the Recycle Bin: {e}"))
    }

    pub(super) fn config_box(&mut self, ctx: &egui::Context) {
        let Some(area) = self.config.open else { return };
        let now = self.config_now(area);
        let sorting = self.sorting.asks();
        let mut page = std::mem::take(&mut self.config);
        let (mut act, mut answer) = (None, (false, false));
        let title = match area {
            Area::Sorting => "Config: mod list and plugins",
            Area::Conflicts => "Config: conflicts",
        };
        let escape = ask_box(ctx, "box-config", title, WIDTH, |ui| {
            egui::ScrollArea::vertical().max_height((fit_to_screen(ctx).y - AROUND).max(180.0)).auto_shrink([false, true]).show(ui, |ui| {
                act = sets_part(ui, &page.sets, &now, &mut page.name, None);
                match area {
                    Area::Sorting => {
                        self.rules_part(ui, &mut page);
                        self.beats_part(ui, &mut page);
                        self.held_part(ui);
                    }
                    Area::Conflicts => self.acks_part(ui),
                }
            });
            let again = (area == Area::Sorting && !sorting).then_some(("Rerun Sort…", "Opens Sort with these choices. It shows what would change, and nothing moves until you press Sort there."));
            answer = bottom(ui, page.said.as_ref(), again);
        });
        page.open = (!escape && !answer.0 && !answer.1).then_some(area);
        self.config = page;
        if let Some(act) = act {
            self.config_act(area, act);
        }
        if answer.0 {
            self.open_sort(true);
        } else if self.config.open.is_none() && sorting {
            self.sort_again();
        }
    }

    /// The switches of the rules, and the kinds with buttons to move them.
    fn rules_part(&mut self, ui: &mut egui::Ui, page: &mut Config) {
        let was = self.sort_rules().clone();
        let mut rules = was.clone();
        let summary = match (rules.kinds, rules.values) {
            (true, true) => "What each mod is for, then what each plugin changes.",
            (true, false) => "What each mod is for.",
            (false, true) => "What each plugin changes.",
            (false, false) => "Only your own answers.",
        };
        table::fold(ui, "config-rules", "How Sort decides", summary, true, |ui| {
            ui.add(egui::Label::new(small("From the top down: your own answers, then these. A plugin always stays below the ones it needs.")).wrap());
            ui.checkbox(&mut rules.kinds, "Go by what each mod is for").on_hover_text("Weather beats textures, a patch beats everything, and everything beats the big bug-fix patches. For plugins only fixes, weather and lighting count.");
            ui.checkbox(&mut rules.values, "Check what each plugin really changes").on_hover_text("A plugin copies a whole record to change one thing in it, so it can put the original values back over another mod's. Sort counts how many each order would lose, and goes for the lower number.");
            ui.checkbox(&mut rules.small, "Point out a much smaller mod that loses to a big one").on_hover_text("A mod for one gun is often meant to win over a pack for all of them. Sort lists these without a tick, so you decide.");
            ui.add_enabled_ui(rules.kinds, |ui| {
                egui::CollapsingHeader::new(RichText::new("The order of the kinds").color(theme::p().text)).id_salt("config-kinds").show(ui, |ui| self.kinds_part(ui, &mut rules));
            });
            if ui.add_enabled(rules != Rules::default(), table::small_button("Defaults")).on_hover_text("Puts back the rules the launcher came with. Your answers, locks and anchors stay.").clicked() {
                rules = Rules::default();
            }
        });
        if rules != was {
            page.said = self.keep_sort_rules(rules).err().map(|e| (e, true));
        }
    }

    fn kinds_part(&self, ui: &mut egui::Ui, rules: &mut Rules) {
        let mut spare: Vec<String> = self.tags_in_use().into_iter().chain(crate::mod_types::TYPES.iter().chain(crate::mod_types::OFFERED).map(ToString::to_string)).chain(self.user_tags.iter().map(|t| t.to_lowercase())).filter(|t| t != "plugin" && !rules.tags.contains(t)).collect();
        spare.sort();
        spare.dedup();
        ui.add(egui::Label::new(small("Mods are put in this order, by their tags. If a mod has several tags, the one lowest here decides. To change a mod's tags, right-click it and choose Tags.")).wrap());
        let (mut swap, mut gone) = (None, None);
        let last = rules.tags.len() - 1;
        for (i, tag) in rules.tags.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.add_enabled(i > 0, theme::button(theme::Kind::Regular, "Up").small()).clicked() {
                    swap = Some((i, i - 1));
                }
                if ui.add_enabled(i < last, theme::button(theme::Kind::Regular, "Down").small()).clicked() {
                    swap = Some((i, i + 1));
                }
                if tag == OTHER {
                    ui.label("everything else").on_hover_text("Mods with none of the tags here.");
                } else {
                    ui.label(tag);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(theme::button(theme::Kind::Regular, "Remove").small()).on_hover_text("Takes this tag out of the rules. Mods that have it are sorted by their other tags, or go under Everything else.").clicked() {
                            gone = Some(i);
                        }
                    });
                }
            });
        }
        if let Some((a, b)) = swap {
            rules.tags.swap(a, b);
        }
        if let Some(i) = gone {
            rules.tags.remove(i);
        }
        if !spare.is_empty() {
            egui::ComboBox::from_id_salt("sort-rules-add").selected_text("Add a tag").show_ui(ui, |ui| {
                for tag in &spare {
                    if ui.add(theme::selectable(theme::Kind::Regular, false, tag)).clicked() {
                        rules.tags.push(tag.clone());
                    }
                }
            });
        }
    }

    /// The player's answers, and two lists to give another.
    fn beats_part(&mut self, ui: &mut egui::Ui, page: &mut Config) {
        let was = self.beats().clone();
        let mut all = was.clone();
        let summary = if all.0.is_empty() { "None yet. When you change a tick in Sort, it's remembered here.".to_string() } else { format!("{}, before any rule.", all.0.len()) };
        table::fold(ui, "config-beats", "Your answers", summary, !all.0.is_empty(), |ui| {
            ui.add(egui::Label::new(small("Which of two wins, because you said so. When you change a tick in Sort, it's remembered here. Take the tick off to have the rules decide again.")).wrap());
            let mut gone = None;
            for (i, beat) in all.0.iter_mut().enumerate() {
                let hit = line(ui, "Remove", "Forgets this answer.", |ui| {
                    ui.add(egui::Checkbox::without_text(&mut beat.on));
                    let ink = if beat.on { theme::p().text } else { theme::p().weak };
                    let text = format!("{} wins over {}", beat.winner, beat.loser);
                    ui.add(egui::Label::new(RichText::new(&text).color(ink)).truncate()).on_hover_text(&text);
                });
                if hit {
                    gone = Some(i);
                }
            }
            if let Some(i) = gone {
                all.0.remove(i);
            }
            let names: Vec<&str> = self.mods.iter().flat_map(|l| &l.entries).map(|e| e.name.as_str()).filter(|n| !plugins::is_base_game_plugin(&n.to_ascii_lowercase())).collect();
            ui.horizontal_wrapped(|ui| {
                for (id, words, pick) in [("config-win", "Pick a plugin", &mut page.win), ("config-lose", "Pick another", &mut page.lose)] {
                    if id == "config-lose" {
                        ui.label("wins over");
                    }
                    let shown = if pick.is_empty() { words } else { pick.as_str() };
                    egui::ComboBox::from_id_salt(id).width(190.0).height(320.0).selected_text(RichText::new(shown).small()).truncate().show_ui(ui, |ui| {
                        for name in &names {
                            if ui.add(theme::selectable(theme::Kind::Regular, pick == name, *name)).clicked() {
                                *pick = (*name).to_string();
                            }
                        }
                    });
                }
                let two = !page.win.is_empty() && !page.lose.is_empty() && page.win != page.lose;
                if ui.add_enabled(two, table::small_button("Add")).on_disabled_hover_text("Pick two different plugins first.").clicked() {
                    all.set(&page.win, &page.lose);
                    (page.win, page.lose) = Default::default();
                }
            });
        });
        if all != was {
            *self.beats() = all;
            page.said = self.keep_beats().err().map(|e| (e, true));
        }
    }

    /// The locked and anchored plugins and the locked mods, each with a button that lets it go.
    fn held_part(&mut self, ui: &mut egui::Ui) {
        let pins = self.plugin_pins.all();
        let mods: Vec<String> = self.mod_rows.iter().filter(|r| r.locked && !r.separator).map(|r| r.name.clone()).collect();
        let summary = match pins.len() + mods.len() {
            0 => "Nothing. Right-click a mod or a plugin to lock it.".to_string(),
            n => format!("{n} locked or anchored."),
        };
        table::fold(ui, "config-held", "Held in place", summary, false, |ui| {
            ui.add(egui::Label::new(small("Sort works around these. Right-click a mod or a plugin to lock it, or a plugin to anchor it to the bottom.")).wrap());
            for (name, at) in &pins {
                let how = at.map_or("anchored to the bottom".to_string(), |at| format!("plugin, locked at number {at}"));
                if line(ui, "Let go", "It moves with the others again.", |ui| {
                    ui.label(small(how));
                    ui.add(egui::Label::new(name).truncate()).on_hover_text(name);
                }) {
                    self.plugin_pins.let_go(name);
                    self.pins_key = None;
                    self.mods_dirty = true;
                }
            }
            for name in &mods {
                if line(ui, "Let go", "It moves with the others again.", |ui| {
                    ui.label(small("mod, locked"));
                    ui.add(egui::Label::new(columns::short_name(name)).truncate()).on_hover_text(name);
                }) {
                    if let Some(row) = self.mod_rows.iter_mut().find(|r| r.name == *name) {
                        row.locked = false;
                        self.mods_dirty = true;
                    }
                }
            }
        });
    }

    fn acks_part(&mut self, ui: &mut egui::Ui) {
        let all = self.acks_list();
        let summary = if all.is_empty() { "None. Right-click a conflict to acknowledge it.".to_string() } else { format!("{} hidden, because you're happy with them.", all.len()) };
        let mut back: Vec<(u64, String)> = Vec::new();
        table::fold(ui, "config-acks", "Acknowledged conflicts", summary, true, |ui| {
            let why = if all.is_empty() { "You haven't acknowledged any. Right-click a conflict you're happy with, choose Acknowledge, and it's hidden until its mods or files change." } else { "These are hidden from the list. One comes back by itself if its mods or files change." };
            ui.add(egui::Label::new(small(why)).wrap());
            if all.len() > 1 && ui.add(table::small_button("Bring all back")).clicked() {
                back.clone_from(&all);
            }
            for (mark, words) in &all {
                if line(ui, "Bring back", "Shows this conflict in the list again.", |ui| {
                    ui.add(egui::Label::new(words).truncate()).on_hover_text(words);
                }) {
                    back.push((*mark, words.clone()));
                }
            }
        });
        if !back.is_empty() {
            self.acks_drop(back);
        }
    }
}

#[cfg(windows)]
fn save_file(title: &str, name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).set_file_name(name).add_filter("Config set", &["json"]).save_file()
}

/// Without a dialog of the system's: into the home folder's logs, which the message names.
#[cfg(not(windows))]
fn save_file(_: &str, name: &str) -> Option<PathBuf> {
    fnv_install::EngineHome::default_root().map(|r| r.join("logs").join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_area_has_a_folder_of_its_own_and_a_tab() {
        let areas: Vec<Area> = MOD_TABS.iter().filter_map(|t| Area::of_tab(t.0)).collect();
        assert_eq!(areas, [Area::Sorting, Area::Conflicts]);
        assert_ne!(Area::Sorting.kind(), Area::Conflicts.kind());
    }

    #[test]
    fn the_sets_are_drawn_and_nothing_happens_by_itself() {
        let now: Set = [("a".to_string(), "1".to_string())].into();
        let all = [("Mine".to_string(), now.clone()), ("Other".to_string(), Set::new())];
        let ctx = egui::Context::default();
        let mut name = "Mine".to_string();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(sets_part(ui, &all, &now, &mut name, None).is_none());
            assert_eq!(bottom(ui, Some(&("Saved.".into(), false)), Some(("Rerun Sort…", "tip"))), (false, false));
        });
        out.textures_delta.clear();
    }
}
