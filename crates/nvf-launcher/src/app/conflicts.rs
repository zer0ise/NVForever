//! The Conflicts tab: the files two enabled mods both have, by what they are, each kind under a
//! heading like the mod list's separators; animation sets that meet inside kNVSE; and the flags
//! on the mods' rows, read on a thread of their own once the page has its lists.

use super::*;
use crate::mod_flags::{self, Facts, Flag, Word};

/// The kinds, in the order shown: `mod_types::file_type`'s, and the rest.
const KINDS: &[(&str, &str)] = &[
    ("model", "Meshes"),
    ("texture", "Textures"),
    ("animation", "Animations"),
    ("sound", "Sounds"),
    ("ui", "Menus"),
    ("script", "Scripts"),
    ("video", "Videos"),
    ("plugin", "Plugins"),
    ("other", "Everything else"),
];

/// The most files listed under one line; all of them can be copied.
const FILES_SHOWN: usize = 300;

/// A mod that wins, and what it wins over whom.
pub(super) struct Line {
    winner: String,
    /// Each loser with the files.
    losers: Vec<(String, Vec<String>)>,
    /// How many different files.
    files: usize,
    /// Why, for a clash that the mod list's order does not decide.
    why: Option<String>,
}

impl Line {
    /// Tells it from every other line while the lists change.
    fn id(&self, kind: &str) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let clash = self.why.as_ref().and(self.losers.first()).map(|(name, _)| name);
        (kind, &self.winner, clash).hash(&mut h);
        h.finish()
    }
}

pub(super) struct Group {
    kind: &'static str,
    title: &'static str,
    files: usize,
    lines: Vec<Line>,
    /// Clips that clash from different folders.
    clips: usize,
}

/// Sorts `clashes` into the kinds, the lines in the mod list's `order`.
fn by_kind(clashes: &HashMap<String, Vec<Clash>>, order: &HashMap<&str, usize>, shown: &dyn Fn(&str, &str) -> bool) -> Vec<Group> {
    let place = |name: &str| order.get(name).copied().unwrap_or(usize::MAX);
    let mut winners: Vec<&String> = clashes.iter().filter(|(_, notes)| notes.iter().any(|n| n.wins)).map(|(name, _)| name).collect();
    winners.sort_by_key(|name| place(name));
    let mut groups: Vec<Group> = KINDS.iter().map(|&(kind, title)| Group { kind, title, files: 0, lines: Vec::new(), clips: 0 }).collect();
    for winner in winners {
        let mut beaten: Vec<&Clash> = clashes[winner].iter().filter(|n| n.wins && shown(winner, &n.other)).collect();
        beaten.sort_by_key(|n| place(&n.other));
        let mut lines: Vec<Line> = KINDS.iter().map(|_| Line { winner: winner.clone(), losers: Vec::new(), files: 0, why: None }).collect();
        let mut seen: HashSet<&str> = HashSet::new();
        for clash in beaten {
            for file in &clash.files {
                let kind = crate::mod_types::file_type(file).and_then(|t| KINDS.iter().position(|(k, _)| *k == t)).unwrap_or(KINDS.len() - 1);
                let line = &mut lines[kind];
                match line.losers.last_mut().filter(|(name, _)| *name == clash.other) {
                    Some((_, files)) => files.push(file.clone()),
                    None => line.losers.push((clash.other.clone(), vec![file.clone()])),
                }
                line.files += usize::from(seen.insert(file.as_str()));
            }
        }
        for (group, line) in groups.iter_mut().zip(lines).filter(|(_, line)| !line.losers.is_empty()) {
            // A file has one winner, so the lines' files add up.
            group.files += line.files;
            group.lines.push(line);
        }
    }
    groups
}

impl App {
    /// Which mod wins each file both it and another enabled mod have. A lower mod wins.
    pub(super) fn conflicts_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Winner").small().color(theme::p().winner));
            ui.label(RichText::new("beats").small().color(theme::p().weak)).on_hover_text("A lower mod in the list wins a file it shares with a higher one. Open a line for the files.");
            ui.label(RichText::new("losers").small().color(theme::p().loser));
            if ui.checkbox(&mut self.conflicts_selected_only, "Selected mods only").on_hover_text("Only the mods selected in the list (Ctrl-click adds one, Shift-click picks a range).").changed() {
                self.conflict_folds.clear();
            }
        });
        self.sort_conflicts();
        let groups = self.conflict_groups.take();
        let top_model = self.tools.iter().position(|t| t.name.to_ascii_lowercase().contains("top model"));
        let mut run = None;
        let mut copied: Option<String> = None;
        egui::ScrollArea::vertical().id_salt("conflict-rows").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let some = groups.iter().flat_map(|(_, g)| g).filter(|g| !g.lines.is_empty());
            let mut none = true;
            for group in some {
                none = false;
                // Closed at first; with a few mods picked, open: there is little to wade through.
                let open = self.conflicts_selected_only != self.conflict_folds.contains(group.kind);
                let mut said = if group.files == 1 { "1 file".to_string() } else { format!("{} files", group.files) };
                if group.clips > 0 {
                    let clips = if group.clips == 1 { "1 clip".to_string() } else { format!("{} clips", group.clips) };
                    said = if group.files > 0 { format!("{said}, {clips} from different folders") } else { format!("{clips} from different folders") };
                }
                let button = matches!(group.kind, "model" | "texture");
                let head = heading_row(ui, group.title, &said, Some(!open), |ui| {
                    if button {
                        let open = ui.add_enabled(top_model.is_some(), theme::button(theme::Kind::Regular, RichText::new("Top Model").small()).small());
                        let open = open.on_hover_text("Opens Top Model, to compare the copies side by side.").on_disabled_hover_text("Add Top Model in the Tools tab first.");
                        if open.clicked() {
                            run = top_model;
                        }
                    }
                });
                if head.clicked() && !self.conflict_folds.remove(group.kind) {
                    self.conflict_folds.insert(group.kind);
                }
                if open {
                    for (i, line) in group.lines.iter().enumerate() {
                        let id = line.id(group.kind);
                        let open = self.conflict_open.contains(&id);
                        let row = conflict_line(ui, line, i % 2 == 1, open);
                        if row.clicked() && !self.conflict_open.remove(&id) {
                            self.conflict_open.insert(id);
                        }
                        row.context_menu(|ui| {
                            if ui.add(theme::button(theme::Kind::Regular, "Copy file paths")).clicked() {
                                copied = Some(line.losers.iter().flat_map(|(_, files)| files.iter().cloned()).collect::<Vec<_>>().join("\n"));
                                ui.close();
                            }
                        });
                        if open {
                            conflict_files(ui, line);
                        }
                    }
                    ui.add_space(4.0);
                }
            }
            if none {
                ui.label(RichText::new("No conflicts between enabled mods.").small().color(theme::p().weak));
            }
        });
        self.conflict_groups = groups;
        if let Some(text) = copied {
            ui.ctx().copy_text(text);
        }
        if let Some(index) = run {
            self.ask_or_run_tool(ui.ctx(), index);
        }
    }

    /// Makes the groups when the clashes, or the mods picked, are not those they were made for.
    fn sort_conflicts(&mut self) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.clash_gen, self.conflicts_selected_only).hash(&mut h);
        if self.conflicts_selected_only {
            let mut picked: Vec<&String> = self.mod_selected.selected.iter().collect();
            picked.sort();
            picked.hash(&mut h);
        }
        let key = h.finish();
        if self.conflict_groups.as_ref().is_some_and(|(made, _)| *made == key) {
            return;
        }
        let order: HashMap<&str, usize> = self.mod_rows.iter().enumerate().map(|(i, r)| (r.name.as_str(), i)).collect();
        let shown = |winner: &str, loser: &str| !self.conflicts_selected_only || self.mod_selected.selected.contains(winner) || self.mod_selected.selected.contains(loser);
        let mut groups = by_kind(&self.clashes, &order, &shown);
        let nothing = HashMap::new();
        let on: Vec<_> = self
            .mod_rows
            .iter()
            .filter(|r| r.on && !r.separator)
            .filter_map(|r| Some((r.name.as_str(), self.folder_files.get(&r.name)?.as_slice(), self.mod_facts.get(&r.name).map_or(&nothing, |f| &f.anims))))
            .collect();
        if let Some(group) = groups.iter_mut().find(|g| g.kind == "animation") {
            for fight in mod_flags::anim_fights(&on).into_iter().filter(|f| shown(&f.winner, &f.loser)) {
                group.clips += fight.clips.len();
                group.lines.push(Line { winner: fight.winner, files: fight.clips.len(), losers: vec![(fight.loser, fight.clips)], why: Some(fight.why) });
            }
        }
        self.conflict_groups = Some((key, groups));
    }

    /// Reads what the flags and the animation clashes need from the mods' files, on a thread of
    /// its own: the page has its lists by then. Until it is done the flags go by names alone.
    pub(super) fn read_facts(&mut self) {
        self.make_flags();
        let Some(home) = &self.home else { return };
        let mods = home.mods();
        let todo: Vec<(String, Vec<String>)> = self.folder_files.iter().map(|(name, files)| (name.clone(), mod_flags::to_read(files))).filter(|(_, files)| !files.is_empty()).collect();
        if todo.is_empty() {
            self.mod_facts.clear();
            self.facts_job = None;
            return;
        }
        let (tx, rx) = channel();
        self.facts_job = Some(rx);
        std::thread::spawn(move || {
            let facts: HashMap<String, Facts> = todo.into_iter().map(|(name, files)| {
                let root = plugins::mod_content_root(&mods.join(&name));
                (name, mod_flags::facts(&root, &files))
            }).collect();
            let _ = tx.send(facts);
        });
    }

    /// Takes the thread's result, and says what is to be said about a mod just installed.
    pub(super) fn poll_facts(&mut self, ctx: &egui::Context) {
        if let Some(job) = &self.facts_job {
            match job.try_recv() {
                Ok(facts) => {
                    self.facts_job = None;
                    self.mod_facts = facts;
                    self.clash_gen += 1;
                    self.make_flags();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return ctx.request_repaint_after(Duration::from_millis(50)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.facts_job = None,
            }
        }
        if let Some(name) = self.flag_new.take() {
            if self.mod_flags.get(&name).is_some_and(Flag::tell) {
                self.flag_box = Some(name);
            }
        }
    }

    fn make_flags(&mut self) {
        let none = std::collections::BTreeSet::new();
        self.mod_flags = self.folder_files.iter().map(|(name, files)| (name.clone(), mod_flags::flag(files, self.mod_facts.get(name).map_or(&none, |f| &f.calls)))).filter(|(_, f)| f.word.is_some() || f.used > 0).collect();
    }
}

/// The colour of a flag. The word says it too.
pub(super) fn flag_ink(word: Option<Word>) -> Color32 {
    let p = theme::p();
    match word {
        Some(Word::Nothing) => p.bad,
        Some(Word::Partly | Word::Unknown) => p.gold,
        Some(Word::BuiltIn) => p.good,
        None => p.weak,
    }
}

/// A heading across a list, coloured as the mod list's separators are: `name`, `said` after it
/// in weaker text, an arrow when it folds, and what `right` puts at its end.
pub(super) fn heading_row(ui: &mut egui::Ui, name: &str, said: &str, folded: Option<bool>, right: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let height = compact::cell_h(ui) + 6.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), if folded.is_some() { Sense::click() } else { Sense::hover() });
    ui.painter().rect_filled(rect, theme::p().radius(4), separator_fill());
    let mut left = rect.left() + 8.0;
    if let Some(folded) = folded {
        fold_arrow(ui, egui::pos2(left + 6.0, rect.center().y), folded, resp.hovered());
        left += 20.0;
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut line = egui::text::LayoutJob::simple_singleline(name.to_string(), font.clone(), theme::p().separator);
    if !said.is_empty() {
        line.append(said, 10.0, egui::TextFormat::simple(font, theme::p().weak));
    }
    let words = ui.fonts_mut(|f| f.layout_job(line));
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).galley(egui::pos2(left, rect.center().y - words.size().y / 2.0), words, theme::p().separator);
    let inside = rect.shrink2(Vec2::new(6.0, 1.0));
    // Beside the list's own layout, so the next row starts under this one.
    right(&mut ui.new_child(egui::UiBuilder::new().max_rect(inside).layout(Layout::right_to_left(Align::Center))));
    if folded.is_some() { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

fn fold_arrow(ui: &egui::Ui, at: egui::Pos2, folded: bool, hot: bool) {
    let points = if folded { [(-2.0, -4.0), (3.5, 0.0), (-2.0, 4.0)] } else { [(-4.0, -2.0), (4.0, -2.0), (0.0, 3.5)] };
    let ink = if hot { theme::p().gold } else { theme::p().weak };
    ui.painter().add(egui::Shape::convex_polygon(points.map(|(x, y)| at + Vec2::new(x, y)).to_vec(), ink, Stroke::NONE));
}

/// One line of a group: who beats whom, cut to the page's width, and how many files. The whole
/// names are in its hover text.
fn conflict_line(ui: &mut egui::Ui, line: &Line, stripe: bool, open: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), compact::cell_h(ui) + 4.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let p = theme::p();
    ui.painter().rect_filled(rect, p.radius(4), if resp.hovered() { p.selected } else { row_fill(stripe) });
    fold_arrow(ui, egui::pos2(rect.left() + 22.0, rect.center().y), !open, resp.hovered());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let count = ui.painter().layout_no_wrap(if line.why.is_some() { format!("{} clips", line.files) } else { line.files.to_string() }, small, p.weak);
    let right = rect.right() - 8.0 - count.size().x;
    ui.painter().galley(egui::pos2(right, rect.center().y - count.size().y / 2.0), count, p.weak);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let left = rect.left() + 34.0;
    let mut job = egui::text::LayoutJob::simple_singleline(columns::short_name(&line.winner).to_string(), font.clone(), p.winner);
    job.append("beats", 7.0, egui::TextFormat::simple(font.clone(), p.weak));
    let names: Vec<&str> = line.losers.iter().map(|(name, _)| columns::short_name(name)).collect();
    job.append(&names.join(", "), 7.0, egui::TextFormat::simple(font, p.loser));
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - left - 10.0).max(40.0));
    let words = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(egui::pos2(left, rect.center().y - words.size().y / 2.0), words, p.text);
    let whole: Vec<&str> = line.losers.iter().map(|(name, _)| name.as_str()).collect();
    let tip = match &line.why {
        Some(why) => format!("{}\nbeats\n{}\n{} clips. {why}", line.winner, whole.join("\n"), line.files),
        None => format!("{}\nbeats\n{}\n{} shared files. The losers' copies are not used.", line.winner, whole.join("\n"), line.files),
    };
    resp.on_hover_text(tip)
}

/// The files of an open line, under the mod that loses them when there are several.
fn conflict_files(ui: &mut egui::Ui, line: &Line) {
    Frame::new().inner_margin(Margin { left: 34, right: 8, top: 0, bottom: 4 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut left = FILES_SHOWN;
        for (name, files) in &line.losers {
            if line.losers.len() > 1 {
                ui.add(egui::Label::new(RichText::new(columns::short_name(name)).small().color(theme::p().loser)).truncate());
            }
            for file in files.iter().take(left) {
                ui.add(egui::Label::new(RichText::new(file).small().color(theme::p().weak)).truncate());
            }
            if files.len() > left {
                ui.label(RichText::new("There are more. Right-click the line to copy them all.").small().color(theme::p().weak));
                return;
            }
            left -= files.len();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_files_are_sorted_by_what_they_are() {
        let rows: Vec<(String, bool)> = ["A", "B", "C"].map(|n| (n.to_string(), true)).to_vec();
        let of = |list: &[&str]| list.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        let files = HashMap::from([
            ("A".to_string(), of(&["textures/a.dds", "meshes/a.nif", "readme.txt", "textures/b.dds.hidden"])),
            ("B".to_string(), of(&["textures/a.dds", "readme.txt", "textures/b.dds.hidden", "nvse/plugins/x.ini"])),
            ("C".to_string(), of(&["textures/a.dds", "meshes/a.nif", "nvse/plugins/x.ini"])),
        ]);
        let clashes = clash_notes(&rows, &files);
        let order = HashMap::from([("A", 0), ("B", 1), ("C", 2)]);
        let groups = by_kind(&clashes, &order, &|_, _| true);
        let got: Vec<_> = groups.iter().filter(|g| !g.lines.is_empty()).map(|g| (g.title, g.files, g.lines.len(), g.lines[0].losers.len())).collect();
        // One texture won over two mods is one file; the readme and the hidden file are none.
        assert_eq!(got, [("Meshes", 1, 1, 1), ("Textures", 1, 1, 2), ("Everything else", 1, 1, 1)]);
        assert!(by_kind(&clashes, &order, &|_, _| false).iter().all(|g| g.lines.is_empty()));
    }
}
