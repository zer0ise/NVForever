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

/// The acknowledged conflicts, in the launcher's home.
const ACKS: &str = "conflicts-acknowledged.txt";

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
    /// What an acknowledgement is kept by: another loser or another file is another conflict.
    mark: u64,
}

impl Line {
    /// A number for exactly this conflict, the same in every version of the launcher (FNV-1a).
    fn made_of(&self, kind: &str) -> u64 {
        let words = [kind, &self.winner, if self.why.is_some() { "clash" } else { "" }].into_iter();
        let words = words.chain(self.losers.iter().flat_map(|(name, files)| std::iter::once(name.as_str()).chain(files.iter().map(String::as_str))));
        words.flat_map(|w| w.bytes().chain([0])).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    }

    /// Its mods, for the file of acknowledged ones.
    fn words(&self) -> String {
        let losers: Vec<&str> = self.losers.iter().map(|(name, _)| name.as_str()).collect();
        format!("{} beats {}", self.winner, losers.join(", ")).replace(['\t', '\n', '\r'], " ")
    }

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
    lines: Vec<Line>,
}

/// Sorts `clashes` into the kinds, the lines in the mod list's `order`.
fn by_kind(clashes: &HashMap<String, Vec<Clash>>, order: &HashMap<&str, usize>, shown: &dyn Fn(&str, &str) -> bool) -> Vec<Group> {
    let place = |name: &str| order.get(name).copied().unwrap_or(usize::MAX);
    let mut winners: Vec<&String> = clashes.iter().filter(|(_, notes)| notes.iter().any(|n| n.wins)).map(|(name, _)| name).collect();
    winners.sort_by_key(|name| place(name));
    let mut groups: Vec<Group> = KINDS.iter().map(|&(kind, title)| Group { kind, title, lines: Vec::new() }).collect();
    for winner in winners {
        let mut beaten: Vec<&Clash> = clashes[winner].iter().filter(|n| n.wins && shown(winner, &n.other)).collect();
        beaten.sort_by_key(|n| place(&n.other));
        let mut lines: Vec<Line> = KINDS.iter().map(|_| Line { winner: winner.clone(), losers: Vec::new(), files: 0, why: None, mark: 0 }).collect();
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
            group.lines.push(line);
        }
    }
    groups
}

fn acks_text<'a>(acks: impl Iterator<Item = (&'a u64, &'a String)>) -> String {
    acks.map(|(mark, words)| format!("{mark:016x}\t{words}\n")).collect()
}

fn acks_of<T: FromIterator<(u64, String)>>(text: &str) -> T {
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(mark, words)| Some((u64::from_str_radix(mark, 16).ok()?, words.to_string()))).collect()
}

impl App {
    /// Which mod wins each file both it and another enabled mod have. A lower mod wins.
    pub(super) fn conflicts_tab(&mut self, ui: &mut egui::Ui) {
        self.sort_conflicts();
        self.read_acks();
        let acked = self.conflict_acks.take().unwrap_or_default();
        let mut top_model = false;
        let hidden = self.conflict_groups.iter().flat_map(|(_, g)| g).flat_map(|g| &g.lines).filter(|l| acked.contains_key(&l.mark)).count();
        table::head(ui, "Conflicts", "When two mods have the same file, the game uses the lower mod's. Open a line to see the files.", "", |ui| {
            top_model = ui.add(table::small_button("Top Model")).on_hover_text("Look at your models and textures side by side, and pick the ones the game uses.").clicked();
            let words = if self.show_acks { format!("Hide acknowledged ({hidden})") } else { format!("Show acknowledged ({hidden})") };
            let tip = "The conflicts you acknowledged. Right-click one to bring it back.";
            if ui.add_enabled(hidden > 0, table::small_button(&words)).on_hover_text(tip).on_disabled_hover_text("Right-click a conflict and choose Acknowledge to hide it.").clicked() {
                self.show_acks = !self.show_acks;
            }
            self.config_button(ui);
        });
        if ui.checkbox(&mut self.conflicts_selected_only, "Selected mods only").on_hover_text("Only the mods selected in the list (Ctrl-click adds one, Shift-click picks a range).").changed() {
            self.conflict_folds.clear();
        }
        // Picking other mods in this frame.
        self.sort_conflicts();
        let show_acks = self.show_acks && hidden > 0;
        let mut ack: Option<(Vec<(u64, String)>, bool)> = None;
        let groups = self.conflict_groups.take();
        let mut compare: Option<(&'static str, compare::Only)> = None;
        let mut copied: Option<String> = None;
        let small = egui::TextFormat::simple(egui::TextStyle::Small.resolve(ui.style()), theme::p().weak);
        let mut first = egui::text::LayoutJob::default();
        for (word, ink) in [("Winner", theme::p().winner), ("beats", theme::p().weak), ("losers", theme::p().loser)] {
            first.append(word, if first.is_empty() { 0.0 } else { 6.0 }, egui::TextFormat { color: ink, ..small.clone() });
        }
        let thin = self.compact;
        table::table(ui, "conflict-rows", first, &[table::Col("Files", "How many files they share.", 44.0)], thin, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut none = true;
            for group in groups.iter().flat_map(|(_, g)| g) {
                let lines: Vec<&Line> = group.lines.iter().filter(|l| show_acks || !acked.contains_key(&l.mark)).collect();
                if lines.is_empty() {
                    continue;
                }
                none = false;
                // A file has one winner, so the lines' files add up.
                let count = |clash: bool| lines.iter().filter(|l| l.why.is_some() == clash).map(|l| l.files).sum::<usize>();
                let (files, clips) = (count(false), count(true));
                // Closed at first; with a few mods picked, open: there is little to wade through.
                let open = self.conflicts_selected_only != self.conflict_folds.contains(group.kind);
                let mut said = if files == 1 { "1 file".to_string() } else { format!("{files} files") };
                if clips > 0 {
                    let clips = if clips == 1 { "1 clip".to_string() } else { format!("{clips} clips") };
                    said = if files > 0 { format!("{said}, {clips} from different folders") } else { format!("{clips} from different folders") };
                }
                let button = matches!(group.kind, "model" | "texture");
                let head = heading_row(ui, group.title, &said, Some(!open), |ui| {
                    if button {
                        let open = ui.add(theme::button(theme::Kind::Regular, RichText::new("Top Model").small()).small());
                        if open.on_hover_text("Compare the copies side by side, and pick the one the game uses.").clicked() {
                            compare = Some((group.kind, None));
                        }
                    }
                });
                if head.clicked() && !self.conflict_folds.remove(group.kind) {
                    self.conflict_folds.insert(group.kind);
                }
                head.context_menu(|ui| {
                    if ui.add(theme::button(theme::Kind::Regular, "Acknowledge all")).on_hover_text("Hides every conflict in this group. One comes back if its mods or files change.").clicked() {
                        ack = Some((lines.iter().map(|l| (l.mark, l.words())).collect(), true));
                        ui.close();
                    }
                });
                if open {
                    for (i, &line) in lines.iter().enumerate() {
                        let done = acked.contains_key(&line.mark);
                        let id = line.id(group.kind);
                        let open = self.conflict_open.contains(&id);
                        let row = conflict_line(ui, line, i % 2 == 1, open, done);
                        if row.clicked() && !self.conflict_open.remove(&id) {
                            self.conflict_open.insert(id);
                        }
                        row.context_menu(|ui| {
                            if button && ui.add(theme::button(theme::Kind::Regular, "Resolve…")).on_hover_text("Compares only these files side by side, to pick the one the game uses.").clicked() {
                                let files = line.losers.iter().flat_map(|(_, files)| files.iter().cloned()).collect();
                                compare = Some((group.kind, Some((files, line.words()))));
                                ui.close();
                            }
                            let (words, tip) = if done { ("Bring back", "Shows this conflict in the list again.") } else { ("Acknowledge", "Hides this conflict, because you're happy with it. It comes back if its mods or files change.") };
                            if ui.add(theme::button(theme::Kind::Regular, words)).on_hover_text(tip).clicked() {
                                ack = Some((vec![(line.mark, line.words())], !done));
                                ui.close();
                            }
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
                table::empty(ui, if hidden > 0 { "Every conflict is acknowledged." } else { "No conflicts between enabled mods." });
            }
            !none
        });
        self.conflict_groups = groups;
        self.conflict_acks = Some(acked);
        if let Some((lines, on)) = ack {
            self.keep_acks(lines, on);
        }
        if let Some(text) = copied {
            ui.ctx().copy_text(text);
        }
        if top_model {
            self.open_compare(ui.ctx(), None, None);
        }
        if let Some((kind, only)) = compare {
            self.open_compare(ui.ctx(), Some(kind), only);
        }
    }

    /// Reads the acknowledged conflicts once: a line each, its number and, for a reader, its mods.
    fn read_acks(&mut self) {
        if self.conflict_acks.is_none() {
            let text = self.home.as_ref().and_then(|h| std::fs::read_to_string(h.root.join(ACKS)).ok()).unwrap_or_default();
            self.conflict_acks = Some(acks_of(&text));
        }
    }

    /// Adds or takes back acknowledgements and writes them.
    fn keep_acks(&mut self, lines: Vec<(u64, String)>, on: bool) {
        let acks = self.conflict_acks.get_or_insert_default();
        for (mark, words) in lines {
            if on {
                acks.insert(mark, words);
            } else {
                acks.remove(&mark);
            }
        }
        if let Err(e) = self.write_acks() {
            self.message = Some((format!("This could not be saved for next time: {e}"), true));
        }
    }

    fn write_acks(&self) -> Result<(), String> {
        let text = acks_text(self.conflict_acks.iter().flatten());
        let Some(path) = self.home.as_ref().map(|h| h.root.join(ACKS)) else { return Ok(()) };
        guard_write(&path, self.game().as_ref()).map_err(|e| e.to_string())?;
        write_whole(&path, text.as_bytes()).map_err(|e| e.to_string())
    }

    /// The acknowledged ones as a config set has them.
    pub(super) fn acks_now(&mut self) -> (String, String) {
        self.read_acks();
        (ACKS.to_string(), acks_text(self.conflict_acks.iter().flatten()))
    }

    /// Puts the acknowledged ones of a config set in the place of these.
    pub(super) fn acks_from(&mut self, text: &str) -> Result<(), String> {
        self.conflict_acks = Some(acks_of(text));
        self.write_acks()
    }

    /// Each acknowledged conflict's number and its mods, for Config.
    pub(super) fn acks_list(&mut self) -> Vec<(u64, String)> {
        self.read_acks();
        self.conflict_acks.iter().flatten().map(|(mark, words)| (*mark, words.clone())).collect()
    }

    pub(super) fn acks_drop(&mut self, marks: Vec<(u64, String)>) {
        self.keep_acks(marks, false);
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
                group.lines.push(Line { winner: fight.winner, files: fight.clips.len(), losers: vec![(fight.loser, fight.clips)], why: Some(fight.why), mark: 0 });
            }
        }
        for group in &mut groups {
            for line in &mut group.lines {
                line.mark = line.made_of(group.kind);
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
        // Not Working yet while its scripts are still to be read.
        let read = |name: &String, files: &[String]| self.mod_facts.contains_key(name) || mod_flags::to_read(files).is_empty();
        self.mod_flags = self.folder_files.iter().map(|(name, files)| (name, files, mod_flags::flag(files, self.mod_facts.get(name).map_or(&none, |f| &f.calls)))).filter(|(name, files, f)| f.word.is_some_and(|w| w != Word::Working || read(name, files))).map(|(name, _, f)| (name.clone(), f)).collect();
    }
}

/// The colour of a flag. The word says it too.
pub(super) fn flag_ink(ui: &egui::Ui, word: Option<Word>) -> Color32 {
    let p = theme::p();
    match word {
        Some(Word::Nothing) => p.bad,
        Some(Word::Partly | Word::Unknown) => p.caution(),
        Some(Word::BuiltIn) => ui.visuals().strong_text_color(),
        Some(Word::Working) => p.go(),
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

pub(super) fn fold_arrow(ui: &egui::Ui, at: egui::Pos2, folded: bool, hot: bool) {
    let points = if folded { [(-2.0, -4.0), (3.5, 0.0), (-2.0, 4.0)] } else { [(-4.0, -2.0), (4.0, -2.0), (0.0, 3.5)] };
    let ink = if hot { theme::p().gold } else { theme::p().weak };
    ui.painter().add(egui::Shape::convex_polygon(points.map(|(x, y)| at + Vec2::new(x, y)).to_vec(), ink, Stroke::NONE));
}

/// One line of a group: who beats whom, cut to the page's width, and how many files. The whole
/// names are in its hover text.
/// An acknowledged one is dimmed.
fn conflict_line(ui: &mut egui::Ui, line: &Line, stripe: bool, open: bool, done: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), compact::cell_h(ui) + 4.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let p = theme::p();
    ui.painter().rect_filled(rect, p.radius(4), if resp.hovered() { p.selected } else { row_fill(stripe) });
    let dim = |c: Color32| if done { c.gamma_multiply(0.45) } else { c };
    fold_arrow(ui, egui::pos2(rect.left() + 22.0, rect.center().y), !open, resp.hovered());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let count = ui.painter().layout_no_wrap(if line.why.is_some() { format!("{} clips", line.files) } else { line.files.to_string() }, small, p.weak);
    let right = rect.right() - 8.0 - count.size().x;
    ui.painter().galley(egui::pos2(right, rect.center().y - count.size().y / 2.0), count, p.weak);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let left = rect.left() + 34.0;
    let mut job = egui::text::LayoutJob::simple_singleline(columns::short_name(&line.winner).to_string(), font.clone(), dim(p.winner));
    job.append("beats", 7.0, egui::TextFormat::simple(font.clone(), dim(p.weak)));
    let names: Vec<&str> = line.losers.iter().map(|(name, _)| columns::short_name(name)).collect();
    job.append(&names.join(", "), 7.0, egui::TextFormat::simple(font, dim(p.loser)));
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - left - 10.0).max(40.0));
    let words = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(egui::pos2(left, rect.center().y - words.size().y / 2.0), words, p.text);
    let whole: Vec<&str> = line.losers.iter().map(|(name, _)| name.as_str()).collect();
    let tip = match &line.why {
        Some(why) => format!("{}\nbeats\n{}\n{} clips. {why}", line.winner, whole.join("\n"), line.files),
        None => format!("{}\nbeats\n{}\n{} shared files. The game uses the first one's.", line.winner, whole.join("\n"), line.files),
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
        let got: Vec<_> = groups.iter().filter(|g| !g.lines.is_empty()).map(|g| (g.title, g.lines[0].files, g.lines.len(), g.lines[0].losers.len())).collect();
        // One texture won over two mods is one file; the readme and the hidden file are none.
        assert_eq!(got, [("Meshes", 1, 1, 1), ("Textures", 1, 1, 2), ("Everything else", 1, 1, 1)]);
        assert!(by_kind(&clashes, &order, &|_, _| false).iter().all(|g| g.lines.is_empty()));
        // An acknowledgement holds for the same mods and files, and for nothing else.
        let texture = |files: &HashMap<String, Vec<String>>| by_kind(&clash_notes(&rows, files), &order, &|_, _| true).into_iter().find(|g| g.kind == "texture").map(|g| g.lines[0].made_of("texture"));
        let mark = texture(&files);
        assert_eq!(texture(&files), mark);
        let mut more = files.clone();
        for name in ["B", "C"] {
            more.get_mut(name).unwrap().push("textures/new.dds".into());
        }
        assert_ne!(texture(&more), mark);
    }
}
