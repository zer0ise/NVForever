//! Mod groups on the Mods page: their headings in the mod list, the box that puts mods in one,
//! and what a heading's menu does. What a group is stands in `crate::mod_groups`.

use super::ask_boxes::{ask_box, buttons, small, text_line};
use super::*;
use crate::mod_groups::{self, Groups, Run};

/// How far a group's mods stand in from its name.
pub(super) const INSET: f32 = 20.0;

/// What was asked of a group, by its place in the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum GroupAct {
    /// The selected mods go in a group: opens the box.
    Add,
    /// The selected mods leave their group.
    TakeOut,
    Fold(usize),
    Rename(usize),
    Select(usize),
    Turn(usize, bool),
    Disband(usize),
}

/// The box: mods for a group, or another name for one.
struct Ask {
    mods: Vec<String>,
    /// The mod that was selected first: the others come to it.
    first: String,
    name: String,
    /// The group that is renamed.
    rename: Option<String>,
}

#[derive(Default)]
pub(super) struct Grouping {
    pub groups: Groups,
    /// Where they show, for the rows as they are in this frame.
    pub runs: Vec<Run>,
    /// The group being dragged, while `App::mod_drag` is on.
    pub drag: Option<usize>,
    /// The mod selected first.
    first: Option<String>,
    ask: Option<Ask>,
}

impl Grouping {
    pub(super) fn asks(&self) -> bool {
        self.ask.is_some()
    }

    /// Whether a folded group hides the row.
    pub(super) fn hides(&self, index: usize) -> bool {
        self.runs.iter().any(|r| (r.start..r.end).contains(&index) && self.groups.0.get(r.group).is_some_and(|g| g.folded))
    }

    /// The gap nearest to `gap` that no group is parted by.
    fn beside(&self, gap: usize) -> usize {
        self.runs.iter().find(|r| gap > r.start && gap < r.end).map_or(gap, |r| if gap - r.start < r.end - gap { r.start } else { r.end })
    }

    /// Keeps which mod was selected first, after a click.
    pub(super) fn note_first(&mut self, picked: &crate::mod_select::ModSelection) {
        if picked.len() == 1 {
            self.first = picked.selected.iter().next().cloned();
        } else if !self.first.as_ref().is_some_and(|f| picked.contains(f)) {
            self.first = picked.anchor.clone().filter(|a| picked.contains(a));
        }
    }
}

fn mods(n: usize) -> String {
    if n == 1 { "1 mod".into() } else { format!("{n} mods") }
}

impl App {
    /// A group's heading, over its first mod, coloured as the mods' rows are: a separator's colour
    /// is for separators. Returns where it stands.
    pub(super) fn group_head(&mut self, ui: &mut egui::Ui, run: Run, stripe: bool, act: &mut Option<GroupAct>) -> egui::Rect {
        let height = self.mod_row_h[0].max(compact::cell_h(ui) + 6.0);
        let (_, rect) = ui.allocate_space(Vec2::new(ui.available_width(), height));
        let Some(group) = self.grouping.groups.0.get(run.group).filter(|_| ui.is_rect_visible(rect)) else { return rect };
        let p = theme::p();
        let g = run.group;
        let on = self.mod_rows.get(run.start..run.end).into_iter().flatten().filter(|r| r.on).count();
        let count = run.end - run.start;
        let away = self.mod_rows.iter().filter(|r| !r.separator && group.mods.iter().any(|m| m.eq_ignore_ascii_case(&r.name))).count().saturating_sub(count);
        let id = ui.scope_id().with(("mod-group", &group.name));
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        let dragged = self.mod_drag.is_some() && self.grouping.drag == Some(g);
        let fill = if dragged { p.selected } else { row_fill(stripe) };
        ui.painter().rect_filled(rect, p.radius(4), theme::box_fill(ui, fill));
        group_mark(ui, rect);
        let grip = rect.left() + MOD_COL_MARGIN;
        for k in [-4.0, 0.0, 4.0] {
            ui.painter().hline(grip + 1.0..=grip + MOD_COL_GRIP - 1.0, rect.center().y + k, Stroke::new(1.5, if dragged { p.gold } else { p.weak }));
        }
        let arrow = egui::Rect::from_center_size(egui::pos2(grip + MOD_COL_GRIP + MOD_COL_GAP + 6.0, rect.center().y), Vec2::new(20.0, height));
        let fold = ui.interact(arrow, id.with("fold"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        conflicts::fold_arrow(ui, arrow.center(), group.folded, fold.hovered());
        let left = grip + MOD_COL_GRIP + MOD_COL_GAP + MOD_COL_BOX + MOD_COL_GAP;
        let font = egui::TextStyle::Body.resolve(ui.style());
        let mut line = egui::text::LayoutJob::simple_singleline(group.name.clone(), font.clone(), p.accent_text);
        let said = if on == count { mods(count) } else { format!("{}, {on} on", mods(count)) };
        line.append(&said, 10.0, egui::TextFormat::simple(font, p.weak));
        line.wrap = egui::text::TextWrapping::truncate_at_width((rect.right().min(ui.clip_rect().right()) - left - 8.0).max(40.0));
        let words = ui.fonts_mut(|f| f.layout_job(line));
        ui.painter().galley(egui::pos2(left, rect.center().y - words.size().y / 2.0), words, p.accent_text);
        let mut tip = format!("{}\nA group. Click to select its mods, drag to move them together. Right-click for the rest.", group.name);
        if away > 0 {
            tip.push_str(&format!("\n{} of it stand somewhere else in the list. Select the group's mods and Add to group… brings them back.", mods(away)));
        }
        let folded = group.folded;
        resp.context_menu(|ui| {
            use super::toolbar::item;
            for (words, tip, what) in [
                (if folded { "Expand group" } else { "Collapse group" }, "Or click the arrow.", GroupAct::Fold(g)),
                ("Rename group…", "Or double-click it.", GroupAct::Rename(g)),
                ("Enable its mods", "", GroupAct::Turn(g, true)),
                ("Disable its mods", "", GroupAct::Turn(g, false)),
                ("Disband group", "Takes the heading away. The mods stay where they are, on or off as they are.", GroupAct::Disband(g)),
            ] {
                if item(ui, true, words, tip) {
                    *act = Some(what);
                }
            }
        });
        if fold.clicked() {
            *act = Some(GroupAct::Fold(g));
        } else if resp.double_clicked() {
            *act = Some(GroupAct::Rename(g));
        } else if resp.clicked() {
            *act = Some(GroupAct::Select(g));
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.mod_drag = Some(run.start);
            self.grouping.drag = Some(g);
        }
        grip_cursor(&resp);
        resp.on_hover_text(tip);
        rect
    }

    /// The selected mods, in the list's order.
    fn picked_mods(&self) -> Vec<String> {
        self.mod_rows.iter().filter(|r| !r.separator && self.mod_selected.contains(&r.name)).map(|r| r.name.clone()).collect()
    }

    pub(super) fn group_act(&mut self, act: GroupAct) {
        let name = |app: &Self, g: usize| app.grouping.groups.0.get(g).map(|g| g.name.clone()).unwrap_or_default();
        match act {
            GroupAct::Add => {
                let mods = self.picked_mods();
                let Some(first) = self.grouping.first.clone().filter(|f| mods.contains(f)).or_else(|| mods.first().cloned()) else { return };
                self.box_error = None;
                self.grouping.ask = Some(Ask { name: columns::short_name(&first).trim().to_string(), mods, first, rename: None });
            }
            GroupAct::TakeOut => {
                let mut groups = self.grouping.groups.clone();
                for name in self.picked_mods() {
                    groups.take_out(&name);
                }
                let rows = self.grouping.groups.mend(&self.mod_rows, &self.mod_rows, &groups, "");
                self.set_groups(groups, rows);
            }
            GroupAct::Fold(g) => {
                if let Some(group) = self.grouping.groups.0.get_mut(g) {
                    group.folded = !group.folded;
                    self.keep_groups();
                }
            }
            GroupAct::Rename(g) => {
                let name = name(self, g);
                self.box_error = None;
                self.grouping.ask = Some(Ask { mods: Vec::new(), first: String::new(), rename: Some(name.clone()), name });
            }
            GroupAct::Select(g) => {
                self.mod_selected.clear();
                let Some(group) = self.grouping.groups.0.get(g) else { return };
                let rows = self.mod_rows.iter().filter(|r| !r.separator && group.mods.iter().any(|m| m.eq_ignore_ascii_case(&r.name)));
                self.mod_selected.selected = rows.map(|r| r.name.clone()).collect();
                self.grouping.first = self.grouping.runs.iter().find(|r| r.group == g).and_then(|r| self.mod_rows.get(r.start)).map(|r| r.name.clone());
                self.mod_selected.anchor.clone_from(&self.grouping.first);
            }
            GroupAct::Turn(g, on) => {
                self.group_act(GroupAct::Select(g));
                self.set_selected_mods(on);
            }
            GroupAct::Disband(g) => {
                if g < self.grouping.groups.0.len() {
                    let gone = self.grouping.groups.0.remove(g);
                    self.grouping.runs.clear();
                    self.keep_groups();
                    self.log_mod(&format!("disbanded the group {}", gone.name));
                    self.message = Some((format!("The group {} is gone. Its mods stay where they are.", gone.name), false));
                }
            }
        }
    }

    /// The groups and the list with them, when it changed. Undo last drag puts the order back.
    fn set_groups(&mut self, groups: Groups, rows: Vec<ModRow>) {
        self.grouping.groups = groups;
        self.grouping.runs.clear();
        if rows != self.mod_rows {
            self.drag_undo = Some(std::mem::replace(&mut self.mod_rows, rows));
            self.mods_dirty = true;
            self.recompute_clashes();
        }
        self.keep_groups();
    }

    /// Writes the groups, as every change to them is kept at once.
    pub(super) fn keep_groups(&mut self) {
        if let Err(e) = self.write_tag_file(mod_groups::FILE, self.grouping.groups.text()) {
            self.message = Some((format!("The groups were not saved: {e}"), true));
        }
    }

    /// A mod's folder has another name, or (`to` is none) is gone.
    pub(super) fn group_follows(&mut self, from: &str, to: Option<&str>) {
        if self.grouping.groups.of(from).is_none() {
            return;
        }
        match to {
            Some(to) => self.grouping.groups.renamed(from, to),
            None => self.grouping.groups.take_out(from),
        }
        self.grouping.runs.clear();
        self.keep_groups();
    }

    /// The list after what is dragged was dropped into `gap`. A mod dropped between two of a
    /// group joins it, and one of a group dropped away from it leaves it. A group is never parted.
    pub(super) fn drop_rows(&mut self, from: usize, gap: usize) -> Vec<ModRow> {
        let rows = self.mod_rows.clone();
        if let Some(g) = self.grouping.drag.take() {
            let gap = self.grouping.beside(gap);
            return self.grouping.runs.iter().find(|r| r.group == g).map_or(rows.clone(), |r| mod_groups::move_block(&rows, r.start, r.end, gap));
        }
        let Some(row) = rows.get(from) else { return rows };
        if row.separator {
            return move_group(&rows, from, self.grouping.beside(gap));
        }
        let runs = &self.grouping.runs;
        let into = runs.iter().find(|r| gap > r.start && gap < r.end).map(|r| r.group);
        let was = runs.iter().find(|r| (r.start..r.end).contains(&from));
        let left = was.is_some_and(|r| gap < r.start || gap > r.end);
        let name = row.name.clone();
        if into.is_some() && into != was.map(|r| r.group) {
            let group = into.and_then(|g| self.grouping.groups.0.get(g)).map(|g| g.name.clone()).unwrap_or_default();
            self.grouping.groups.put(&group, &[name]);
            self.keep_groups();
        } else if left {
            self.grouping.groups.take_out(&name);
            self.keep_groups();
        }
        reorder_mods(&rows, from, move_target(from, gap))
    }

    /// The list with the box's mods in its group: a new one stands where the first selected mod
    /// is, and one there is already stays where it is.
    fn grouped(&self, ask: &Ask) -> (Groups, Vec<ModRow>) {
        let (old, name) = (&self.grouping.groups, ask.name.trim());
        let mut groups = old.clone();
        groups.put(name, &ask.mods);
        let there = old.runs(&self.mod_rows).into_iter().find(|r| old.0[r.group].name.eq_ignore_ascii_case(name));
        let rows = match there {
            Some(run) => {
                let mut names: Vec<String> = self.mod_rows[run.start..run.end].iter().map(|r| r.name.clone()).collect();
                let first = names[0].clone();
                names.extend(ask.mods.iter().cloned());
                mod_groups::gather(&self.mod_rows, &names, &first)
            }
            None => mod_groups::gather(&self.mod_rows, &ask.mods, &ask.first),
        };
        let rows = old.mend(&self.mod_rows, &rows, &groups, name);
        (groups, rows)
    }

    /// Whose files the game would use instead with the list as `next`: who wins then, over whom,
    /// and how many files. The most files first.
    fn new_winners(&self, next: &[ModRow]) -> Vec<(String, String, usize)> {
        let place: HashMap<&str, usize> = next.iter().enumerate().filter(|(_, r)| !r.separator).map(|(i, r)| (r.name.as_str(), i)).collect();
        let mut out: Vec<(String, String, usize)> = Vec::new();
        for (name, notes) in &self.clashes {
            for note in notes.iter().filter(|n| n.wins && place.get(name.as_str()) < place.get(n.other.as_str())) {
                out.push((note.other.clone(), name.clone(), note.files.len()));
            }
        }
        out.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.cmp(b)));
        out
    }

    pub(super) fn group_box(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.grouping.ask.take() else { return };
        let mut answer = (false, false);
        let title = if ask.rename.is_some() { "Rename group" } else { "Add to group" };
        let escape = ask_box(ctx, "box-group", title, 480.0, |ui| {
            if ask.rename.is_none() {
                ui.add(egui::Label::new(small(format!("{} under a heading you can collapse. Name it, or keep the name of the mod you selected first.", mods(ask.mods.len())))).wrap());
                ui.add_space(4.0);
            }
            let enter = text_line(ui, "box-group-text", &mut ask.name, "Name of the group", f32::INFINITY);
            if ask.rename.is_none() {
                let names: Vec<String> = self.grouping.groups.0.iter().map(|g| g.name.clone()).collect();
                if !names.is_empty() {
                    ui.add_space(6.0);
                    ui.label(small("Or one you have:"));
                    egui::ScrollArea::vertical().id_salt("box-group-names").max_height(110.0).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for name in names {
                                if ui.add(theme::selectable(theme::Kind::Regular, name.eq_ignore_ascii_case(ask.name.trim()), RichText::new(&name).small())).clicked() {
                                    ask.name = name;
                                }
                            }
                        });
                    });
                }
                let flips = if ask.name.trim().is_empty() { Vec::new() } else { self.new_winners(&self.grouped(&ask).1) };
                if !flips.is_empty() {
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(RichText::new("These mods aren't next to each other yet. Bringing them together changes whose files the game uses:").color(theme::p().caution())).wrap());
                    for (winner, loser, files) in flips.iter().take(6) {
                        let files = if *files == 1 { "1 file".to_string() } else { format!("{files} files") };
                        ui.add(egui::Label::new(small(format!("{} will beat {} ({files})", columns::short_name(winner), columns::short_name(loser)))).wrap());
                    }
                    if flips.len() > 6 {
                        ui.label(small(format!("and {} more", flips.len() - 6)));
                    }
                    ui.add(egui::Label::new(small("Undo last drag, in the right-click menu, puts the order back.")).wrap());
                }
            }
            self.box_error_line(ui);
            answer = buttons(ui, if ask.rename.is_some() { "Rename" } else { "Add" }, "Cancel");
            answer.0 |= enter;
        });
        if !answer.0 {
            if !answer.1 && !escape {
                self.grouping.ask = Some(ask);
            }
            return;
        }
        let name = ask.name.trim().replace('\t', " ");
        if name.is_empty() {
            self.box_error = Some("Type a name for the group.".into());
            self.grouping.ask = Some(ask);
            return;
        }
        ask.name = name.clone();
        if let Some(old) = &ask.rename {
            if self.grouping.groups.0.iter().any(|g| g.name.eq_ignore_ascii_case(&name) && g.name != *old) {
                self.box_error = Some(format!("There is a group named {name} already. Pick another name."));
                self.grouping.ask = Some(ask);
                return;
            }
            if let Some(group) = self.grouping.groups.0.iter_mut().find(|g| g.name == *old) {
                group.name = name;
            }
            self.keep_groups();
            return;
        }
        let (groups, rows) = self.grouped(&ask);
        self.message = Some((format!("{} in the group {name}.", mods(ask.mods.len())), false));
        self.log_mod(&format!("put {} in the group {name}", ask.mods.join(", ")));
        self.set_groups(groups, rows);
    }
}

/// The line at the left of a group's rows.
pub(super) fn group_mark(ui: &egui::Ui, row: egui::Rect) {
    ui.painter().rect_filled(row.with_max_x(row.left() + 3.0), 0.0, theme::p().gold_dim);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drop_beside_a_group_never_parts_it() {
        let g = Grouping { runs: vec![Run { group: 0, start: 2, end: 6 }], ..Default::default() };
        assert_eq!([1, 2, 3, 4, 5, 6, 7].map(|gap| g.beside(gap)), [1, 2, 2, 6, 6, 6, 7]);
    }

    #[test]
    fn the_first_selected_mod_is_kept_while_more_are_added() {
        use crate::mod_select::{ClickKind, ModSelection};
        let (mut g, mut s) = (Grouping::default(), ModSelection::default());
        let list = ["a", "b", "c", "d"];
        for (kind, name, first) in [(ClickKind::Plain, "c", "c"), (ClickKind::Toggle, "a", "c"), (ClickKind::Range, "d", "a"), (ClickKind::Plain, "b", "b")] {
            s.click(kind, name, &list);
            g.note_first(&s);
            if kind != ClickKind::Range {
                assert_eq!(g.first.as_deref(), Some(first), "{name}");
            }
        }
    }
}
