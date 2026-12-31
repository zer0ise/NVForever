//! Top Model's Config: what is hidden, what was kept as it is, the models that were changed, and
//! saved sets of the first two. A set is used as one change, so Undo takes it back.

use super::super::config::{bottom, sets_part, SetAct, AROUND, WIDTH};
use super::*;
use crate::config_sets::{self as sets, Set};

/// Its folder of saved sets.
const KIND: &str = "top-model";
/// The hidden files in a set: a line each, the mod and the file.
const HIDDEN: &str = "hidden.txt";

pub(super) struct Page {
    sets: Vec<(String, Set)>,
    name: String,
    said: Option<(String, bool)>,
    /// What is chosen now, and what of the page it was made from.
    now: Set,
    made: Option<(u64, usize)>,
}

/// A set that is to be used, asked first.
#[derive(Clone)]
pub(super) struct Swap {
    pub name: String,
    pub files: Vec<Rename>,
    /// Files of the set that are no longer there.
    pub gone: usize,
    pub kept: HashSet<u64>,
}

fn hidden_text(all: &std::collections::BTreeSet<(String, String)>) -> String {
    all.iter().map(|(owner, key)| format!("{owner}\t{key}\n")).collect()
}

fn hidden_of(text: &str) -> std::collections::BTreeSet<(String, String)> {
    text.lines().filter_map(|l| l.split_once('\t')).map(|(o, k)| (o.to_string(), k.to_string())).collect()
}

impl Compare {
    fn choices(&self) -> Set {
        [(HIDDEN.to_string(), hidden_text(&self.index().hidden_now())), (top::KEPT.to_string(), top::kept_text(&self.kept))].into()
    }
}

impl App {
    pub(super) fn compare_config_button(&mut self, ui: &mut egui::Ui, c: &mut Compare) {
        let tip = "Everything you decided in Top Model: the files that are hidden, what you kept as it was, and the models you changed. Save it as a set, or swap to another.";
        if ui.add_enabled(c.loading.is_none() && !c.editing.busy(), theme::button(theme::Kind::Regular, RichText::new("Config…").small())).on_hover_text(tip).clicked() {
            self.compare_config_open(c);
        }
    }

    fn compare_config_open(&mut self, c: &mut Compare) {
        let Some(home) = self.home.clone() else { return };
        self.edits_open(c);
        let now = c.choices();
        let mut said = None;
        let mut all = sets::list(&home.root, KIND);
        if all.is_empty() {
            said = sets::save(&home.root, KIND, sets::FIRST, &now).err().map(|e| (e, true));
            all = sets::list(&home.root, KIND);
        }
        c.config = Some(Page { sets: all, name: String::new(), said, now, made: None });
    }

    pub(super) fn compare_config(&mut self, ctx: &egui::Context, c: &mut Compare, running: bool, act: &mut Option<Act>) {
        // A question about it stands in front.
        if c.sure.is_some() {
            return;
        }
        let Some(mut page) = c.config.take() else { return };
        let made = Some((c.turn, c.kept.len()));
        if page.made != made {
            page.now = c.choices();
            page.made = made;
        }
        let edits = c.editing.list.take().unwrap_or_default();
        let mods: Vec<(usize, String, usize)> = {
            let index = c.index();
            index.hidden_by_mod().into_iter().map(|(i, n)| (i, index.mods[i].0.clone(), n)).collect()
        };
        let busy = if running { Some("The game is running. Close it first.") } else { c.again.is_some().then_some("Wait until it has looked for conflicts again.") };
        let (mut set, mut flip, mut answer) = (None, None, (false, false));
        let escape = ask_box(ctx, "box-top-model-config", "Config: Top Model", WIDTH, |ui| {
            egui::ScrollArea::vertical().max_height((fit_to_screen(ctx).y - AROUND).max(180.0)).auto_shrink([false, true]).show(ui, |ui| {
                set = sets_part(ui, &page.sets, &page.now, &mut page.name, busy);
                let files: usize = mods.iter().map(|m| m.2).sum();
                let summary = if files == 0 { "Nothing is hidden.".to_string() } else { format!("{} in {}.", many(files, "file"), many(mods.len(), "mod")) };
                table::fold(ui, "config-hidden", "Hidden files", summary, false, |ui| {
                    ui.add(egui::Label::new(small("The game ignores these models and textures. Bring a mod's files back and your mod order decides which copy is used. Undo hides them again.")).wrap());
                    if mods.len() > 1 && ui.add_enabled(busy.is_none(), table::small_button("Bring all back")).on_disabled_hover_text(busy.unwrap_or_default()).clicked() {
                        *act = Some(Act::Back(None));
                    }
                    for (i, name, n) in &mods {
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(busy.is_none(), table::small_button("Bring back")).on_disabled_hover_text(busy.unwrap_or_default()).clicked() {
                                    *act = Some(Act::Back(Some(*i)));
                                }
                                ui.label(small(many(*n, "file")));
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(columns::short_name(name)).truncate()).on_hover_text(name));
                            });
                        });
                    }
                });
                let summary = if c.kept.is_empty() { "None.".to_string() } else { format!("{}, not listed any more.", many(c.kept.len(), "conflict")) };
                table::fold(ui, "config-kept", "Kept as they were", summary, false, |ui| {
                    ui.add(egui::Label::new(small("Conflicts where you said the copy in use is the right one. One comes back by itself if its mods or files change.")).wrap());
                    if ui.add_enabled(!c.kept.is_empty(), table::small_button("Ask me about all of them again")).clicked() {
                        *act = Some(Act::Kept(HashSet::new()));
                    }
                });
                let mine = edits.iter().filter(|e| !e.of_a_plugin() && !e.undone).count();
                let summary = if mine == 0 { "None. Also where NifSkope and BodySlide are.".to_string() } else { format!("{} changed. Also where NifSkope and BodySlide are.", many(mine, "model")) };
                table::fold(ui, "config-edits", "Model edits", summary, false, |ui| {
                    ui.add(egui::Label::new(small("These aren't part of a set. Each one can be put back by itself, and done again.")).wrap());
                    flip = self.edits_part(ui, c, &edits, running);
                });
            });
            answer = bottom(ui, page.said.as_ref(), None);
        });
        c.editing.list = Some(edits);
        if let Some(set) = set {
            page.said = self.compare_set(c, &mut page, set).map(|r| r.map_or_else(|e| (e, true), |said| (said, false)));
        }
        if escape || answer.1 {
            c.editing.list = None;
        } else {
            c.config = Some(page);
        }
        if let Some(id) = flip {
            self.edit_flip(ctx, c, &id);
        }
    }

    /// Saves or bins a set at once; using one is asked first, with what it changes.
    fn compare_set(&mut self, c: &mut Compare, page: &mut Page, act: SetAct) -> Option<Result<String, String>> {
        let done = match act {
            SetAct::Use(name) => {
                let set = page.sets.iter().find(|(n, _)| *n == name).map(|(_, s)| s.clone()).unwrap_or_default();
                let text = |file: &str| set.get(file).map(String::as_str).unwrap_or_default();
                let (files, gone) = c.index().towards(&hidden_of(text(HIDDEN)));
                c.sure = Some(Sure::Swap(Swap { name, files, gone, kept: top::kept_of(text(top::KEPT)) }));
                return None;
            }
            SetAct::Save(name) => self.save_set(KIND, &name, &page.now).inspect(|_| page.name.clear()),
            SetAct::Delete(name) => self.drop_set(KIND, &name),
            SetAct::Export(name) => self.export_set(&page.sets, &name),
            SetAct::Import => self.import_set(KIND, &page.now),
        };
        if done.as_ref().is_ok_and(String::is_empty) {
            return None;
        }
        page.sets = self.home.as_ref().map(|h| sets::list(&h.root, KIND)).unwrap_or_default();
        Some(done)
    }

    /// Puts a set's hidden files and kept conflicts in the place of these.
    pub(super) fn compare_swap(&mut self, c: &mut Compare, home: &EngineHome, swap: Swap) -> Result<String, String> {
        let (hide, back) = (swap.files.iter().filter(|f| f.hide).count(), swap.files.iter().filter(|f| !f.hide).count());
        if !swap.files.is_empty() {
            self.compare_change(c, home, &format!("Used the set {}", swap.name), swap.files)?;
        }
        top::write_kept(&home.root, &swap.kept)?;
        c.kept = swap.kept;
        c.turn += 1;
        let said = format!("Using {}. {hide} hidden, {back} brought back.", swap.name);
        if let Some(page) = &mut c.config {
            page.said = Some((said.clone(), false));
        }
        Ok(said)
    }
}

/// The question before a set is used.
pub(super) fn swap_words(s: &Swap) -> String {
    let (hide, back) = (s.files.iter().filter(|f| f.hide).count(), s.files.iter().filter(|f| !f.hide).count());
    let mut out = match (hide, back) {
        (0, 0) => "The same files are hidden, so only what you kept as it was changes.".to_string(),
        (h, 0) => format!("{} will be hidden. Undo brings them back.", many(h, "file")),
        (0, b) => format!("{} will be brought back. Undo hides them again.", many(b, "file")),
        (h, b) => format!("{} will be hidden, and {} brought back. Undo takes that back.", many(h, "file"), b),
    };
    if s.gone > 0 {
        out += &format!(" {} of the set {} there any more, and {} left out.", many(s.gone, "file"), if s.gone == 1 { "isn't" } else { "aren't" }, if s.gone == 1 { "is" } else { "are" });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hidden_files_of_a_set_come_back_as_written() {
        let all: std::collections::BTreeSet<(String, String)> = [("A mod".to_string(), "meshes/a.nif".to_string()), ("B".into(), "textures/b.dds".into())].into();
        assert_eq!(hidden_of(&hidden_text(&all)), all);
        assert!(hidden_of("").is_empty());
    }

    #[test]
    fn the_question_says_what_changes() {
        let file = |hide| Rename { owner: "A".into(), key: "meshes/a.nif".into(), hide };
        let swap = |files, gone| Swap { name: "Mine".into(), files, gone, kept: HashSet::new() };
        assert_eq!(swap_words(&swap(vec![file(true), file(true), file(false)], 0)), "2 files will be hidden, and 1 brought back. Undo takes that back.");
        assert!(swap_words(&swap(vec![file(false)], 1)).ends_with("1 file of the set isn't there any more, and is left out."));
    }
}
