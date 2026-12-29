//! The mod table's columns: which are shown, how wide each is, and the heading that changes both
//! (drag a heading to move its column, drag an edge, double-click one for the standard width, Ctrl or Shift+click headings to resize
//! several together, right-click to choose). Kept in `[Launcher] ModColumns`.

use super::*;

/// A column after the name. The name has the room the others leave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ModCol {
    Tags,
    Conflicts,
    Priority,
    Functions,
    Plugins,
    Version,
    NexusId,
    Installed,
    Notes,
}

impl ModCol {
    /// In the order they stand in the table at first.
    pub(super) const ALL: [ModCol; 9] = [ModCol::Tags, ModCol::Conflicts, ModCol::Priority, ModCol::Functions, ModCol::Plugins, ModCol::Version, ModCol::NexusId, ModCol::Installed, ModCol::Notes];

    /// Its name in the INI, its heading, its width and whether it shows at first, its tooltip.
    fn about(self) -> (&'static str, &'static str, f32, bool, &'static str) {
        match self {
            ModCol::Tags => ("tags", "Tags", 106.0, true, "What the mod's files are, or your own tags."),
            ModCol::Conflicts => ("conflicts", "Conflicts", 118.0, true, "Mods it shares files with: how many it wins over and loses to."),
            ModCol::Priority => ("priority", "Load Order", 78.0, true, "A higher number sits lower and wins a loose-file conflict."),
            ModCol::Functions => ("flags", "Functions", 118.0, true, "Whether the mod's script extender functions and DLLs work in NVForever: Working, Partly, Does nothing, Unknown or Built in. Hover a word for the numbers. Empty: it uses none."),
            ModCol::Plugins => ("plugins", "Plugins", 80.0, false, "How many plugins the mod has."),
            ModCol::Version => ("version", "Version", 87.0, false, "From the name of the mod's download."),
            ModCol::NexusId => ("nexus", "Nexus ID", 93.0, false, "The mod's number on Nexus, from the name of its download."),
            ModCol::Installed => ("installed", "Installed", 135.0, false, "When it was installed here."),
            ModCol::Notes => ("notes", "Notes", 181.0, false, "Your note. Double-click here on a mod's row to write one."),
        }
    }

    fn title(self) -> &'static str {
        self.about().1
    }
}

const NARROWEST: f32 = 36.0;
const WIDEST: f32 = 600.0;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Columns {
    /// By `ModCol as usize`, as `on` is.
    width: [f32; ModCol::ALL.len()],
    on: [bool; ModCol::ALL.len()],
    /// Every column, in the order they stand, hidden ones too.
    order: Vec<ModCol>,
}

impl Default for Columns {
    fn default() -> Self {
        Self { width: ModCol::ALL.map(|c| c.about().2), on: ModCol::ALL.map(|c| c.about().3), order: ModCol::ALL.to_vec() }
    }
}

impl Columns {
    /// From `ModColumns`: `type:96,tags:108,-plugins:52`, in the columns' order, a hidden one with
    /// a minus. What it does not name stands after the rest, as at first.
    pub(super) fn read(text: Option<&str>) -> Self {
        let mut out = Self::default();
        let mut order: Vec<ModCol> = Vec::new();
        for part in text.unwrap_or("").split(',') {
            let (name, width) = part.trim().split_once(':').unwrap_or((part.trim(), ""));
            let on = !name.starts_with('-');
            let Some(i) = ModCol::ALL.iter().position(|c| c.about().0 == name.trim_start_matches('-')) else { continue };
            out.on[i] = on;
            if !order.contains(&ModCol::ALL[i]) {
                order.push(ModCol::ALL[i]);
            }
            if let Some(w) = width.parse::<f32>().ok().filter(|w| w.is_finite()) {
                out.width[i] = w.clamp(NARROWEST, WIDEST);
            }
        }
        order.extend(ModCol::ALL.into_iter().filter(|c| !order.contains(c)).collect::<Vec<_>>());
        out.order = order;
        out
    }

    pub(super) fn text(&self) -> String {
        self.order.iter().map(|&c| format!("{}{}:{:.0}", if self.on[c as usize] { "" } else { "-" }, c.about().0, self.width(c))).collect::<Vec<_>>().join(",")
    }

    pub(super) fn shown(&self) -> Vec<ModCol> {
        self.order.iter().copied().filter(|c| self.on[*c as usize]).collect()
    }

    /// Puts `col` before shown column `gap`, or after the last one shown.
    fn move_to(&mut self, col: ModCol, gap: usize) {
        let before = self.shown().get(gap).copied();
        if before == Some(col) {
            return;
        }
        let last = self.shown().into_iter().rfind(|&c| c != col);
        self.order.retain(|&c| c != col);
        let at = |c: Option<ModCol>| c.and_then(|c| self.order.iter().position(|&o| o == c));
        let at = at(before).or_else(|| at(last).map(|i| i + 1)).unwrap_or(0);
        self.order.insert(at, col);
    }

    pub(super) fn width(&self, col: ModCol) -> f32 {
        self.width[col as usize]
    }

    /// The room the shown columns take, each with the gap before it.
    pub(super) fn taken(&self) -> f32 {
        self.shown().into_iter().map(|c| self.width(c) + MOD_COL_GAP).sum()
    }

    /// Drags the edge before shown column `at` by `dx`: the column on its left gets what the one
    /// on its right gives, so the edge stays under the pointer and nothing else moves. Left of
    /// the first is the name, which has `name` points and keeps `NAME_NARROWEST`.
    fn drag(&mut self, at: usize, dx: f32, name: f32) {
        let shown = self.shown();
        let Some(&right) = shown.get(at) else { return };
        let left = at.checked_sub(1).map(|i| shown[i]);
        let spare = left.map_or(name - NAME_NARROWEST, |l| self.width(l) - NARROWEST).max(0.0);
        let dx = dx.clamp(-spare, (self.width(right) - NARROWEST).max(0.0));
        self.width[right as usize] -= dx;
        if let Some(l) = left {
            self.width[l as usize] += dx;
        }
    }

    /// Drags the edge before shown column `at` with the columns `picked` picked: they all grow or
    /// shrink by the same, and the edge stays under the pointer. With a picked column on the
    /// edge's right, pulling left widens them; with one on its left only, pulling right does.
    /// The name, `name` points wide, gives and takes the rest.
    fn drag_picked(&mut self, at: usize, dx: f32, name: f32, picked: &[ModCol]) {
        let shown = self.shown();
        let is = |i: usize| shown.get(i).is_some_and(|c| picked.contains(c));
        if picked.len() < 2 || !(is(at) || at.checked_sub(1).is_some_and(is)) {
            return self.drag(at, dx, name);
        }
        let group: Vec<ModCol> = shown.iter().copied().filter(|c| picked.contains(c)).collect();
        let count = group.len() as f32;
        // How much each grows; `give` is what the unpicked column on the right gives for it.
        let give = !is(at);
        let by = if give { dx } else { -dx / (at..shown.len()).filter(|&i| is(i)).count() as f32 };
        let narrow = group.iter().map(|&c| self.width(c)).fold(f32::MAX, f32::min);
        let wide = group.iter().map(|&c| self.width(c)).fold(0.0, f32::max);
        let spare = (name - NAME_NARROWEST).max(0.0);
        let mut most = (WIDEST - wide).min(if give { spare / (count - 1.0) } else { spare / count });
        if give {
            most = most.min(self.width(shown[at]) - NARROWEST);
        }
        let by = by.clamp((NARROWEST - narrow).min(0.0), most.max(0.0)).round();
        for col in group {
            self.width[col as usize] += by;
        }
        if give {
            self.width[shown[at] as usize] -= by;
        }
    }

    fn fit(&mut self, col: ModCol, longest: f32) {
        self.width[col as usize] = longest.ceil().clamp(NARROWEST, WIDEST);
    }
}

/// What the table is sorted by: a column (`None`: the name), and whether from the end.
pub(super) type Sort = (Option<ModCol>, bool);

/// The sort after a click on the heading of `col`: up, then down, then the list's own order.
fn next_sort(now: Option<Sort>, col: Option<ModCol>) -> Option<Sort> {
    match now {
        Some((c, false)) if c == col => Some((col, true)),
        Some((c, true)) if c == col => None,
        _ => Some((col, false)),
    }
}

/// What a row is sorted by: its numbers first, then its words.
type SortKey = (Vec<u64>, String);

/// The numbers in a version, so 1.10 comes after 1.9, then the version itself (1.4a, 1.4b).
fn version_key(version: &str) -> SortKey {
    (version.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect(), version.to_lowercase())
}

/// The places in `keys`, sorted. One with nothing to sort by (`None`) comes last both ways, and
/// equal ones keep the list's order.
fn sorted_view(mut keys: Vec<(usize, Option<SortKey>)>, down: bool) -> Vec<usize> {
    keys.sort_by(|(_, a), (_, b)| match (a, b) {
        (Some(a), Some(b)) => if down { b.cmp(a) } else { a.cmp(b) },
        (a, b) => a.is_none().cmp(&b.is_none()),
    });
    keys.into_iter().map(|(i, _)| i).collect()
}

/// The least room the name keeps.
pub(super) const NAME_NARROWEST: f32 = 80.0;

/// A mod's number on Nexus and its version, from the name its download had: Nexus's old form
/// `Name-12345-1-2-1700000000`, or its new one `Name 12345 1.2 2026-06-15T20-38Z R3pdMTpm`.
pub(super) fn nexus_name(folder: &str) -> Option<(u32, String)> {
    let number = |s: &str| s.trim().parse::<u32>().ok().filter(|n| (10..10_000_000).contains(n) && !s.starts_with('0'));
    let words: Vec<&str> = folder.split(' ').collect();
    let is_day = |w: &str| w.len() > 11 && w.as_bytes()[10] == b'T' && w.is_char_boundary(10) && w[..10].split('-').map(str::len).eq([4, 2, 2]);
    if let Some(at) = words.iter().position(|w| is_day(w)) {
        // The version may be missing.
        let id = |i: usize| at.checked_sub(i).and_then(|i| number(words[i]));
        return id(2).map(|n| (n, words[at - 1].to_string())).or_else(|| id(1).map(|n| (n, String::new())));
    }
    let parts: Vec<&str> = folder.split('-').collect();
    let last = parts.last()?.trim();
    let stamped = last.len() >= 9 && last.bytes().all(|b| b.is_ascii_digit());
    let end = if stamped { parts.len() - 1 } else { parts.len() };
    // A name can hold a small number of its own ("Fallout-3-..."): one of four digits or more first.
    let find = |least: usize| (1..end).find(|&i| parts[i].trim().len() >= least && number(parts[i]).is_some());
    let at = find(4).or_else(|| find(2))?;
    // Without a time after it, only a number with a version after it is Nexus's.
    if !stamped && at + 1 >= end {
        return None;
    }
    // The version ends where the parts stop beginning with a figure.
    let version: Vec<&str> = parts[at + 1..end].iter().map(|p| p.trim()).take_while(|p| p.starts_with(|c: char| c.is_ascii_digit() || matches!(c, 'v' | 'V'))).collect();
    Some((number(parts[at])?, version.join(".")))
}

/// A mod's name without what Nexus put after it: the number, the version and the time.
pub(super) fn short_name(folder: &str) -> &str {
    let Some((id, _)) = nexus_name(folder) else { return folder };
    let id = id.to_string();
    let cut = folder.match_indices(&id).map(|(i, _)| i).find(|&i| {
        let after = folder[i + id.len()..].chars().next();
        folder[..i].ends_with([' ', '-']) && after.is_none_or(|c| matches!(c, ' ' | '-'))
    });
    let short = cut.map_or(folder, |i| folder[..i].trim_end_matches([' ', '-']));
    if short.is_empty() { folder } else { short }
}

impl App {
    /// What a column says about row `i`, as plain text: for the table and to fit its width.
    pub(super) fn mod_col_text(&self, col: ModCol, i: usize) -> String {
        let name = &self.mod_rows[i].name;
        match col {
            ModCol::Tags => self.shown_tags(name).join(" · "),
            ModCol::Conflicts => match self.clash_counts.get(name) {
                Some(&(wins, loses, _, _)) if wins + loses > 0 => format!("wins {wins} · loses {loses}"),
                _ => String::new(),
            },
            ModCol::Priority => crate::modlist::priority(self.mod_rows.iter().take(i).filter(|r| !r.separator).count()).to_string(),
            ModCol::Functions => self.mod_flags.get(name).map(|f| f.label().to_string()).unwrap_or_default(),
            ModCol::Plugins => self.folder_counts.get(name).filter(|n| **n > 0).map(ToString::to_string).unwrap_or_default(),
            ModCol::Version => nexus_name(name).map(|(_, v)| v).unwrap_or_default(),
            ModCol::NexusId => nexus_name(name).map(|(n, _)| n.to_string()).unwrap_or_default(),
            ModCol::Installed => self.mod_sources.get(name).and_then(|s| s.rsplit_once(" · ")).map(|(_, when)| log_tab::local_time(when.trim())).unwrap_or_default(),
            ModCol::Notes => self.mod_notes.get(name).and_then(|n| n.lines().find(|l| !l.trim().is_empty())).map(|l| l.trim().to_string()).unwrap_or_default(),
        }
    }

    /// The rows' places in the order they are shown: the list's own, or the mods by the sort.
    pub(super) fn mod_view(&self) -> Vec<usize> {
        let all = 0..self.mod_rows.len();
        let Some((col, down)) = self.mod_sort else { return all.collect() };
        let words = |text: String| (!text.is_empty()).then(|| (Vec::new(), text.to_lowercase()));
        let number = |n: usize| (n > 0).then(|| (vec![n as u64], String::new()));
        let key = |i: usize| {
            let name = &self.mod_rows[i].name;
            match col {
                None => words(name.clone()),
                Some(ModCol::Priority) => Some((vec![i as u64], String::new())),
                // The worst first.
                Some(ModCol::Functions) => self.mod_flags.get(name).and_then(|f| f.word).map(|w| (vec![w as u64], String::new())),
                Some(ModCol::Plugins) => number(self.folder_counts.get(name).copied().unwrap_or(0)),
                Some(ModCol::NexusId) => nexus_name(name).map(|(id, _)| (vec![u64::from(id)], String::new())),
                Some(ModCol::Version) => nexus_name(name).filter(|(_, v)| !v.is_empty()).map(|(_, v)| version_key(&v)),
                // By the mods it loses to, then those it wins over.
                Some(ModCol::Conflicts) => self.clash_counts.get(name).filter(|(w, l, _, _)| w + l > 0).map(|&(w, l, _, _)| (vec![l as u64, w as u64], String::new())),
                Some(col) => words(self.mod_col_text(col, i)),
            }
        };
        sorted_view(all.filter(|&i| !self.mod_rows[i].separator).map(|i| (i, key(i))).collect(), down)
    }

    /// The width that shows a column's heading and its longest entry whole.
    fn fit_mod_col(&mut self, ui: &egui::Ui, col: ModCol) {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let wide = |text: String| ui.painter().layout_no_wrap(text, font.clone(), Color32::WHITE).size().x + 4.0;
        let longest = (0..self.mod_rows.len()).filter(|&i| !self.mod_rows[i].separator).map(|i| wide(self.mod_col_text(col, i))).fold(wide(col.title().into()), f32::max);
        self.columns.fit(col, longest);
        self.save_columns = true;
    }

    /// The table's heading, over the rows' own cells. Returns where the edges between the
    /// columns stand.
    pub(super) fn mod_header(&mut self, ui: &mut egui::Ui, name_w: f32) -> Vec<f32> {
        let shown = self.columns.shown();
        self.col_picked.retain(|c| shown.contains(c));
        let mut edges = Vec::with_capacity(shown.len());
        let head = Frame::new().inner_margin(Margin::symmetric(MOD_COL_MARGIN as i8, 3)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.x = MOD_COL_GAP;
            ui.horizontal(|ui| {
                ui.allocate_exact_size(Vec2::new(MOD_COL_GRIP, 18.0), Sense::hover());
                mod_cell(ui, MOD_COL_BOX, |_| {});
                let sort = self.mod_sort;
                let title = |ui: &mut egui::Ui, col: Option<ModCol>, text: &str, tip: &str| {
                    let sorted = sort.filter(|(by, _)| *by == col);
                    let ink = if sorted.is_some() { theme::p().gold } else { theme::p().accent_text };
                    let label = ui.add(egui::Label::new(RichText::new(text).small().color(ink)).selectable(false).truncate()).on_hover_text(format!("{tip}\nClick to sort by it, again to reverse, a third time for the list's own order. Drag to move the column."));
                    if let Some((_, down)) = sorted {
                        // An arrow after the word: up for the smallest first.
                        let (c, d) = (label.rect.right_center() + Vec2::new(8.0, 0.0), if down { -1.0 } else { 1.0 });
                        ui.painter().add(egui::Shape::convex_polygon(vec![c + Vec2::new(-4.0, 2.0 * d), c + Vec2::new(4.0, 2.0 * d), c + Vec2::new(0.0, -3.0 * d)], ink, Stroke::NONE));
                    }
                };
                mod_cell(ui, name_w, |ui| title(ui, None, "Mod", "Search matches a mod's name, tags and note."));
                for &col in &shown {
                    edges.push(ui.cursor().left() - MOD_COL_GAP / 2.0);
                    if self.col_picked.contains(&col) {
                        let cell = egui::Rect::from_min_size(ui.cursor().min - Vec2::new(MOD_COL_GAP / 2.0, 3.0), Vec2::new(self.columns.width(col) + MOD_COL_GAP, 24.0));
                        ui.painter().rect_filled(cell, 0.0, theme::p().selection);
                    }
                    mid_cell(ui, self.columns.width(col), |ui| title(ui, Some(col), col.title(), col.about().4));
                }
            });
        });
        let rect = head.response.rect;
        let resp = ui.interact(rect, ui.scope_id().with("mod-heading"), Sense::click_and_drag());
        self.drag_heading(ui, &resp, &shown, &edges);
        if resp.clicked() {
            let at = resp.interact_pointer_pos().and_then(|p| edges.iter().rposition(|&x| p.x >= x));
            let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
            // The first plain click after picking only lets the picked ones go.
            if !ctrl && !shift && self.col_picked.is_empty() {
                self.mod_sort = next_sort(self.mod_sort, at.map(|i| shown[i]));
            }
            pick(&mut self.col_picked, &shown, at, ctrl, shift);
        }
        egui::Popup::context_menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| self.mod_columns_menu(ui));
        // Down to where the rows' own lines begin.
        let tall = egui::Rangef::new(rect.top(), rect.bottom() + ui.spacing().item_spacing.y);
        for (at, &x) in edges.iter().enumerate() {
            ui.painter().vline(x, tall, faint());
            let grab = egui::Rect::from_x_y_ranges(x - 4.0..=x + 4.0, rect.y_range());
            let edge = ui.interact(grab, ui.scope_id().with(("mod-edge", at)), Sense::click_and_drag()).on_hover_text_at_pointer("Drag to resize. Double-click for the standard width. Ctrl or Shift+click headings to resize several together.");
            if edge.hovered() || edge.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                ui.painter().vline(x, rect.y_range(), Stroke::new(2.0, theme::p().gold));
            }
            if edge.drag_started() {
                self.col_drag = ui.input(|i| i.pointer.press_origin()).map(|p| (at, p.x, name_w, self.columns.clone()));
            }
            if edge.double_clicked() {
                // The column the edge ends; the name has what is left, so its edge is the next's.
                let col = shown[at.saturating_sub(1)];
                let beside = [Some(shown[at]), at.checked_sub(1).map(|i| shown[i])];
                let all = if beside.iter().flatten().any(|c| self.col_picked.contains(c)) { self.col_picked.clone() } else { vec![col] };
                for col in all {
                    self.columns.width[col as usize] = col.about().2;
                }
                self.save_columns = true;
            }
        }
        ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::p().line));
        edges
    }

    /// A heading being dragged to another place: a gold line shows where it would stand.
    fn drag_heading(&mut self, ui: &egui::Ui, heading: &egui::Response, shown: &[ModCol], edges: &[f32]) {
        if heading.drag_started_by(egui::PointerButton::Primary) {
            let from = ui.input(|i| i.pointer.press_origin()).and_then(|p| edges.iter().rposition(|&x| p.x >= x));
            self.col_move = from.map(|i| shown[i]);
        }
        let Some(col) = self.col_move else { return };
        let (down, pointer) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        // The gap nearest the pointer: before each column, and after the last.
        let ends: Vec<f32> = edges.iter().copied().chain(edges.last().map(|x| x + self.columns.width(shown[shown.len() - 1]) + MOD_COL_GAP)).collect();
        let gap = pointer.and_then(|p| (0..ends.len()).min_by(|&a, &b| (ends[a] - p.x).abs().total_cmp(&(ends[b] - p.x).abs())));
        if down {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if let (Some(gap), Some(p)) = (gap, pointer) {
                let ink = theme::p().gold;
                ui.painter().vline(ends[gap], heading.rect.y_range(), Stroke::new(3.0, ink));
                // Its name goes along with the pointer, over everything.
                let over = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("mod-heading-drag")));
                let words = over.layout_no_wrap(col.title().into(), egui::TextStyle::Small.resolve(ui.style()), ink);
                let card = egui::Rect::from_min_size(p + Vec2::new(12.0, 10.0), words.size() + Vec2::new(12.0, 6.0));
                over.rect(card, theme::p().radius(4), theme::p().card, Stroke::new(1.0, theme::p().gold_dim), egui::StrokeKind::Inside);
                over.galley(card.min + Vec2::new(6.0, 3.0), words, ink);
            }
            return;
        }
        self.col_move = None;
        if let Some(gap) = gap {
            self.columns.move_to(col, gap);
            self.save_columns = true;
        }
    }

    /// Follows an edge being dragged. Before the table is laid out, so its heading and its rows
    /// have the same widths in every frame; from where the drag began and in whole points, so
    /// the edge stays under the pointer and the text does not shiver.
    pub(super) fn drag_mod_edge(&mut self, ui: &egui::Ui) {
        let Some((at, from, name, start)) = &self.col_drag else { return };
        match ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos())) {
            (true, Some(p)) => {
                let mut now = start.clone();
                now.drag_picked(*at, (p.x - from).round(), *name, &self.col_picked);
                self.columns = now;
            }
            _ => {
                self.col_drag = None;
                self.save_columns = true;
            }
        }
    }

    /// The heading's right-click menu.
    fn mod_columns_menu(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Columns").small().color(theme::p().weak));
        ui.label(RichText::new("Drag a heading to move its column.").small().color(theme::p().weak));
        for col in self.columns.order.clone() {
            let on = &mut self.columns.on[col as usize];
            self.save_columns |= ui.checkbox(on, col.title()).on_hover_text(col.about().4).changed();
        }
        ui.separator();
        let mut wrap = self.wrap_notes;
        if ui.checkbox(&mut wrap, "Wrap notes").on_hover_text("Shows each note whole, on as many lines as it needs.").changed() {
            self.set_wrap_notes(wrap);
        }
        if ui.add(theme::button(theme::Kind::Regular, "Fit all columns")).on_hover_text("Each as wide as its longest entry. The name takes the rest.").clicked() {
            for col in self.columns.shown() {
                self.fit_mod_col(ui, col);
            }
            ui.close();
        }
        if ui.add(theme::button(theme::Kind::Regular, "Defaults")).on_hover_text("The columns, order and widths the launcher came with.").clicked() {
            self.columns = Columns::default();
            self.save_columns = true;
            ui.close();
        }
    }

    pub(super) fn set_wrap_notes(&mut self, on: bool) {
        self.wrap_notes = on;
        self.note_row_h.clear();
        self.set_launcher_key("WrapNotes", if on { "1" } else { "0" });
    }

    /// Keeps the columns in the INI once a drag ends or a choice is made.
    pub(super) fn keep_columns(&mut self) {
        if std::mem::take(&mut self.save_columns) {
            let text = self.columns.text();
            self.set_launcher_key("ModColumns", &text);
            if let Some(w) = self.plugin_origin_w {
                self.set_launcher_key("PluginOriginWidth", &format!("{w:.0}"));
            }
        }
    }
}

/// A click on the heading of shown column `at` (`None`: the name's): with Ctrl one more or one
/// less, with Shift all from the one picked last, else none.
fn pick(picked: &mut Vec<ModCol>, shown: &[ModCol], at: Option<usize>, ctrl: bool, shift: bool) {
    let Some(&col) = at.and_then(|i| shown.get(i)).filter(|_| ctrl || shift) else { return picked.clear() };
    if shift {
        let from = picked.last().and_then(|last| shown.iter().position(|c| c == last));
        if let (Some(from), Some(to)) = (from, at) {
            let last = shown[from];
            for &c in &shown[from.min(to)..=from.max(to)] {
                if !picked.contains(&c) {
                    picked.push(c);
                }
            }
            // It stays the one a next Shift+click counts from.
            picked.retain(|&c| c != last);
            picked.push(last);
            return;
        }
    }
    match picked.iter().position(|&c| c == col) {
        Some(i) => {
            picked.remove(i);
        }
        None => picked.push(col),
    }
}

fn faint() -> Stroke {
    Stroke::new(1.0, theme::p().line.gamma_multiply(0.6))
}

/// Where mods stand under each other, from the first one's top to the last one's bottom, given
/// whether each row is a separator and its place (`NOTHING` for a hidden one).
pub(super) fn mod_runs<'a>(rows: impl Iterator<Item = (bool, &'a egui::Rect)>) -> Vec<egui::Rangef> {
    let mut runs: Vec<egui::Rangef> = Vec::new();
    let mut open = false;
    for (separator, rect) in rows.filter(|(_, rect)| **rect != egui::Rect::NOTHING) {
        match runs.last_mut().filter(|_| open && !separator) {
            Some(run) => run.max = rect.bottom(),
            None if !separator => runs.push(rect.y_range()),
            None => {}
        }
        open = !separator;
    }
    runs
}

/// Faint lines at the columns' edges, beside the mods only.
pub(super) fn column_lines(ui: &egui::Ui, edges: &[f32], beside: &[egui::Rangef]) {
    let seen = ui.clip_rect().y_range();
    for run in beside.iter().filter(|run| run.max >= seen.min && run.min <= seen.max) {
        for &x in edges {
            ui.painter().vline(x, run.intersection(seen), faint());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_moves_with_the_pointer_and_nothing_else_does() {
        let mut c = Columns::default();
        let (taken, name) = (c.taken(), 300.0);
        // Between Tags and Conflicts.
        c.drag(1, 20.0, name);
        assert_eq!((c.width(ModCol::Tags), c.width(ModCol::Conflicts)), (126.0, 98.0));
        assert_eq!(c.taken(), taken);
        // Neither column goes below the narrowest.
        c.drag(1, 500.0, name);
        assert_eq!(c.width(ModCol::Conflicts), NARROWEST);
        c.drag(1, -500.0, name);
        assert_eq!(c.width(ModCol::Tags), NARROWEST);
        // The name's edge: what Tags gives, the name has; and the name keeps its least.
        c.drag(0, -1000.0, name);
        assert_eq!(c.width(ModCol::Tags), NARROWEST + name - NAME_NARROWEST);
    }

    #[test]
    fn picked_columns_change_together_and_the_edge_follows() {
        use ModCol::{Priority, Functions, Conflicts, Tags};
        // Where the edge before column `at` stands, from the table's left.
        let edge = |c: &Columns, at: usize| -c.shown()[at..].iter().map(|&x| c.width(x) + MOD_COL_GAP).sum::<f32>();
        let grown = |c: &Columns| [Tags, Conflicts, Priority, Functions].map(|x| c.width(x) - Columns::default().width(x));
        // The edge between Conflicts and Priority, both picked: pulled left, both widen.
        let mut c = Columns::default();
        c.drag_picked(2, -20.0, 400.0, &[Conflicts, Priority]);
        assert_eq!(grown(&c), [0.0, 20.0, 20.0, 0.0]);
        assert_eq!(edge(&c, 2) - edge(&Columns::default(), 2), -20.0);
        // Functions is not picked: pulled right, it gives and the picked ones widen.
        let mut c = Columns::default();
        c.drag_picked(3, 15.0, 400.0, &[Conflicts, Priority]);
        assert_eq!(grown(&c), [0.0, 15.0, 15.0, -15.0]);
        assert_eq!(edge(&c, 3) - edge(&Columns::default(), 3), 15.0);
        // They stop together: at the narrowest, and when the name has no more to give.
        let mut c = Columns::default();
        c.drag_picked(0, 900.0, 400.0, &[Tags, Conflicts]);
        assert_eq!(grown(&c), [-70.0, -70.0, 0.0, 0.0]);
        let mut c = Columns::default();
        c.drag_picked(0, -900.0, 100.0, &[Tags, Conflicts]);
        assert_eq!(grown(&c), [10.0, 10.0, 0.0, 0.0]);
        // An edge that touches no picked column moves as ever.
        let mut c = Columns::default();
        c.drag_picked(1, 10.0, 400.0, &[Priority, Functions]);
        assert_eq!(grown(&c), [10.0, -10.0, 0.0, 0.0]);
    }

    #[test]
    fn headings_are_picked_as_in_a_file_list() {
        use ModCol::{Priority, Functions, Conflicts, Tags};
        let shown = Columns::default().shown();
        let mut p = Vec::new();
        pick(&mut p, &shown, Some(1), true, false);
        pick(&mut p, &shown, Some(3), true, false);
        assert_eq!(p, [Conflicts, Functions]);
        pick(&mut p, &shown, Some(3), true, false);
        assert_eq!(p, [Conflicts]);
        pick(&mut p, &shown, Some(3), false, true);
        assert_eq!(p, [Priority, Functions, Conflicts], "from Conflicts, which stays the start");
        pick(&mut p, &shown, Some(0), false, true);
        assert!(p.contains(&Tags) && p.last() == Some(&Conflicts));
        pick(&mut p, &shown, Some(2), false, false);
        assert!(p.is_empty());
    }

    #[test]
    fn a_heading_sorts_up_then_down_then_not() {
        let tags = Some(ModCol::Tags);
        let up = next_sort(None, tags);
        assert_eq!(up, Some((tags, false)));
        assert_eq!(next_sort(up, tags), Some((tags, true)));
        assert_eq!(next_sort(Some((tags, true)), tags), None);
        assert_eq!(next_sort(up, None), Some((None, false)), "another column starts again");
        // Numbers as numbers, nothing last both ways, equal ones as they stood.
        let keys = |v: &[&str]| v.iter().enumerate().map(|(i, v)| (i, (!v.is_empty()).then(|| version_key(v)))).collect::<Vec<_>>();
        let list = ["1.10", "", "1.9", "0.21b", "1.9", "1.4a", "1.4b"];
        assert_eq!(sorted_view(keys(&list), false), [3, 5, 6, 2, 4, 0, 1]);
        assert_eq!(sorted_view(keys(&list), true), [0, 2, 4, 6, 5, 3, 1]);
    }

    #[test]
    fn a_column_is_moved_and_the_order_kept() {
        use ModCol::{Conflicts, Functions, Priority, Tags};
        let mut c = Columns::default();
        assert_eq!(c.shown(), [Tags, Conflicts, Priority, Functions]);
        c.move_to(Priority, 0);
        assert_eq!(c.shown(), [Priority, Tags, Conflicts, Functions]);
        // To the end, and to its own place from either side, which changes nothing.
        c.move_to(Functions, 0);
        c.move_to(Functions, 4);
        c.move_to(Priority, 3);
        assert_eq!(c.shown(), [Tags, Conflicts, Priority, Functions]);
        c.move_to(Tags, 0);
        c.move_to(Tags, 1);
        assert_eq!(c.shown(), [Tags, Conflicts, Priority, Functions]);
        // Widths go with their columns, hidden ones keep a place, and the INI has it all.
        c.move_to(Conflicts, 0);
        assert_eq!((c.width(Conflicts), c.order.len()), (118.0, ModCol::ALL.len()));
        assert_eq!(Columns::read(Some(&c.text())), c);
        // An INI from before the order, or with a column twice, still has each once.
        let odd = Columns::read(Some("notes:90,tags:80,notes:70"));
        assert_eq!((odd.order.len(), odd.order[0], odd.order[1]), (ModCol::ALL.len(), ModCol::Notes, Tags));
    }

    #[test]
    fn lines_run_beside_mods_and_stop_at_separators() {
        let row = |y: f32| egui::Rect::from_min_size(egui::pos2(0.0, y), Vec2::new(100.0, 20.0));
        // Separator, two mods, a separator, a hidden mod, a separator, one mod.
        let rows = [(true, row(0.0)), (false, row(30.0)), (false, row(60.0)), (true, row(90.0)), (false, egui::Rect::NOTHING), (true, row(120.0)), (false, row(150.0))];
        let runs = mod_runs(rows.iter().map(|(s, r)| (*s, r)));
        assert_eq!(runs, [egui::Rangef::new(30.0, 80.0), egui::Rangef::new(150.0, 170.0)]);
    }

    #[test]
    fn columns_are_kept_and_a_broken_line_does_no_harm() {
        let mut c = Columns::default();
        c.on[ModCol::Notes as usize] = true;
        c.on[ModCol::Priority as usize] = false;
        c.fit(ModCol::Notes, 201.3);
        assert_eq!(Columns::read(Some(&c.text())), c);
        assert_eq!(Columns::read(None), Columns::default());
        let odd = Columns::read(Some("tags:NaN,,-conflicts,wat:3,priority:9999"));
        assert_eq!((odd.width(ModCol::Tags), odd.width(ModCol::Priority)), (106.0, WIDEST));
        assert!(!odd.shown().contains(&ModCol::Conflicts));
    }

    #[test]
    fn a_download_name_tells_the_number_and_the_version() {
        let ok = |name: &str, id: u32, version: &str| assert_eq!(nexus_name(name), Some((id, version.to_string())), "{name}");
        ok("B42 Optics-81641-0-21b-1707330650", 81641, "0.21b");
        ok("00 - Pool Items-82577-1-0-1692282849", 82577, "1.0");
        ok("Better Posture V1_0-50804-1-0", 50804, "1.0");
        ok("Too Many Companions 100798 0.9.2 2026-12-20T12-53Z LgBMRMoX", 100798, "0.9.2");
        ok("NVForever Menu 101179 1 2026-12-21T09-00Z abcdefgh", 101179, "1");
        assert_eq!(short_name("B42 Optics-81641-0-21b-1707330650"), "B42 Optics");
        assert_eq!(short_name("Too Many Companions 100798 0.9.2 2026-12-20T12-53Z LgBMRMoX"), "Too Many Companions");
        assert_eq!(short_name("SIGMA walk - people only"), "SIGMA walk - people only");
        for none in ["SIGMA walk - people only", "No Indoor Dust - NVF", "My mod 2", "Real Time Settler ESM-36922", "", "é-é"] {
            assert_eq!(nexus_name(none), None, "{none}");
        }
    }
}
