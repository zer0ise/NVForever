//! The look the Mods page's tabs of rows share, taken from the Plugins tab: a line with the tab's
//! name, a count and small buttons, then a table with a border, column headings that stay while
//! its rows scroll, and every other row a little lighter. What folds out looks as the FAQ does.

use super::*;

/// How far a row's cells stand in from its ends.
const INSET: f32 = 10.0;
/// Between two cells.
const GAP: f32 = 8.0;

/// A column at the right of the table: its heading, what the heading's hover says, its width.
#[derive(Clone, Copy)]
pub(super) struct Col(pub &'static str, pub &'static str, pub f32);

/// What a row says at the left: a name of up to two lines or, with something under it, of one.
#[derive(Default)]
pub(super) struct Words<'a> {
    pub name: &'a str,
    pub under: &'a str,
    /// The colour of what is under it, when it is not the usual one.
    pub ink: Option<Color32>,
    /// The hover text: the name when it is empty.
    pub tip: &'a str,
}

/// A button in a tab's first line.
pub(super) fn small_button(text: &str) -> theme::ThemedButton<'static> {
    theme::button(theme::Kind::Regular, RichText::new(text).small())
}

/// A tab's first line: its name, `said` after it, and its buttons.
pub(super) fn head(ui: &mut egui::Ui, name: &str, tip: &str, said: &str, buttons: impl FnOnce(&mut egui::Ui)) {
    ui.scope(|ui| {
        // As tall as the buttons, so the words stand in their middle.
        ui.spacing_mut().interact_size.y = 28.0;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(name).small().color(theme::p().accent_text)).on_hover_text(tip);
            if !said.is_empty() {
                ui.label(RichText::new(said).small().color(theme::p().weak));
            }
            buttons(ui);
        });
    });
}

/// Words that fold out under a heading, as a topic of the FAQ does; `summary` shows while it is closed.
pub(super) fn fold(ui: &mut egui::Ui, id: &str, name: &str, summary: impl Into<RichText>, open: bool, add: impl FnOnce(&mut egui::Ui)) {
    let shown = egui::CollapsingHeader::new(crate::builtin::title(name)).id_salt(("fold", id)).default_open(open).show(ui, add);
    if shown.body_response.is_none() {
        ui.add(egui::Label::new(summary.into().small()).wrap());
    }
    ui.add_space(4.0);
}

/// The rooms of a row `rect` wide: what is left for the name, then a column each.
fn rooms(rect: egui::Rect, cols: &[Col]) -> (egui::Rect, Vec<egui::Rect>) {
    let mut right = rect.right() - INSET;
    let mut out = Vec::with_capacity(cols.len());
    for col in cols.iter().rev() {
        out.push(egui::Rect::from_x_y_ranges(right - col.2..=right, rect.y_range()));
        right -= col.2 + GAP;
    }
    out.reverse();
    (egui::Rect::from_x_y_ranges(rect.left() + INSET..=right.max(rect.left() + INSET + 24.0), rect.y_range()), out)
}

/// The table's border and its headings (`first` over the names). The rows' width, which leaves room
/// for the scroll bar, and where the border is.
pub(super) fn frame(ui: &mut egui::Ui, id: &str, first: impl Into<egui::WidgetText>, cols: &[Col]) -> (f32, egui::Rect) {
    let bar = ui.spacing().scroll.allocated_width();
    let font = egui::TextStyle::Small.resolve(ui.style());
    let height = ui.fonts_mut(|f| f.row_height(&font)) + 8.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let line = Stroke::new(1.0, theme::p().line);
    let (name, rooms) = rooms(rect.with_max_x(rect.right() - bar), cols);
    ui.new_child(egui::UiBuilder::new().max_rect(name).layout(Layout::left_to_right(Align::Center))).add(egui::Label::new(first.into()).truncate());
    for (col, room) in cols.iter().zip(rooms).filter(|(col, _)| !col.0.is_empty()) {
        ui.painter().vline(room.left() - GAP / 2.0, rect.y_range(), line);
        ui.painter().text(room.center(), egui::Align2::CENTER_CENTER, col.0, font.clone(), theme::p().weak);
        if !col.1.is_empty() {
            ui.interact(room, ui.scope_id().with((id, col.0)), Sense::hover()).on_hover_text(col.1);
        }
    }
    ui.painter().hline(rect.x_range(), rect.bottom(), line);
    let bottom = ui.max_rect().bottom().min(ui.clip_rect().bottom());
    let whole = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), bottom));
    border(ui, whole);
    ((rect.width() - bar).max(120.0), whole)
}

fn border(ui: &egui::Ui, whole: egui::Rect) {
    ui.painter().rect_stroke(whole, theme::p().radius(4), Stroke::new(1.0, theme::p().line), egui::StrokeKind::Inside);
}

/// Whether a table as wide as the page leaves a name less than a few words beside `cols`.
pub(super) fn narrow(ui: &egui::Ui, cols: &[Col]) -> bool {
    ui.available_width() - cols.iter().map(|c| c.2 + GAP).sum::<f32>() < 150.0
}

/// The table: [`frame`] and, scrolling in it, its rows. `rows` says whether there were any.
pub(super) fn table(ui: &mut egui::Ui, id: &str, first: impl Into<egui::WidgetText>, cols: &[Col], thin: bool, rows: impl FnOnce(&mut egui::Ui) -> bool) {
    let (width, whole) = frame(ui, id, first, cols);
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_max_width(width);
        if thin {
            compact::thin_rows(ui);
        }
        if rows(ui) {
            let end = end_room(ui);
            end_of_list(ui, end);
        }
    });
    // Again, over the rows' ends.
    border(ui, whole);
}

/// What a table says in place of rows, or under the last one shown.
pub(super) fn empty(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    Frame::new().inner_margin(Margin::symmetric(INSET as i8, 0)).show(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(text).small().color(theme::p().weak)).wrap());
    });
    ui.add_space(10.0);
}

/// A heading's small weak words, for [`table`].
pub(super) fn heading(text: &str) -> RichText {
    RichText::new(text).small().color(theme::p().weak)
}

/// `text` on up to `rows` lines `width` wide, with … where it is cut.
fn cut(ui: &egui::Ui, text: &str, style: egui::TextStyle, ink: Color32, width: f32, rows: usize) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), style.resolve(ui.style()), ink, width.max(24.0));
    job.wrap.max_rows = rows;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// A row, two lines of text tall whatever is in it: every other one lighter, `picked` in the
/// colour of a chosen one. `cell` draws each column, from its right end and in the row's middle.
pub(super) fn row(ui: &mut egui::Ui, id: impl egui::AsIdSalt, (stripe, picked): (bool, bool), sense: Sense, cols: &[Col], words: &Words<'_>, mut cell: impl FnMut(usize, &mut egui::Ui)) -> egui::Response {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let height = (ui.fonts_mut(|f| f.row_height(&body)) * 2.0).max(28.0) + if ui.spacing().interact_size.y < 20.0 { 2.0 } else { 8.0 };
    let (_, rect) = ui.allocate_space(Vec2::new(ui.available_width(), height));
    let id = ui.scope_id().with(id);
    let resp = ui.interact(rect, id, sense);
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let p = theme::p();
    let fill = if picked { p.selected } else { row_fill(stripe) };
    ui.painter().rect_filled(rect, p.radius(4), theme::box_fill(ui, fill));
    if picked {
        ui.painter().rect_stroke(rect, p.radius(4), Stroke::new(1.0, p.gold_dim), egui::StrokeKind::Inside);
    }
    let (name, rooms) = rooms(rect, cols);
    let first = cut(ui, words.name, egui::TextStyle::Body, p.text, name.width(), if words.under.is_empty() { 2 } else { 1 });
    let under = (!words.under.is_empty()).then(|| cut(ui, words.under, egui::TextStyle::Small, words.ink.unwrap_or(p.weak), name.width(), 1));
    let tall = first.size().y + under.as_ref().map_or(0.0, |u| u.size().y);
    let at = egui::pos2(name.left(), name.center().y - tall / 2.0);
    let below = at + Vec2::new(0.0, first.size().y);
    ui.painter().galley(at, first, p.text);
    if let Some(under) = under {
        ui.painter().galley(below, under, p.weak);
    }
    for (k, room) in rooms.into_iter().enumerate() {
        cell(k, &mut ui.new_child(egui::UiBuilder::new().id_salt((id, k)).max_rect(room).layout(Layout::right_to_left(Align::Center))));
    }
    let tip = if words.tip.is_empty() { words.name } else { words.tip };
    // Over the name alone: a button has a text of its own.
    if resp.hover_pos().is_some_and(|at| name.contains(at)) { resp.on_hover_text(tip) } else { resp }
}

/// Lines in the middle of a cell, small, each in its colour.
pub(super) fn middle(ui: &mut egui::Ui, lines: &[(&str, Color32)], tip: &str) {
    let room = ui.max_rect();
    let drawn: Vec<_> = lines.iter().filter(|l| !l.0.is_empty()).map(|(text, ink)| cut(ui, text, egui::TextStyle::Small, *ink, room.width(), 1)).collect();
    let mut y = room.center().y - drawn.iter().map(|g| g.size().y).sum::<f32>() / 2.0;
    for galley in drawn {
        let size = galley.size();
        ui.painter().galley(egui::pos2(room.center().x - size.x / 2.0, y), galley, theme::p().weak);
        y += size.y;
    }
    if !tip.is_empty() {
        ui.interact(room, ui.scope_id().with("cell"), Sense::hover()).on_hover_text(tip);
    }
}

/// How wide a cell with `names` as buttons is.
pub(super) fn buttons_width(ui: &egui::Ui, names: &[&str]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let words: f32 = names.iter().map(|n| ui.painter().layout_no_wrap((*n).to_string(), font.clone(), theme::p().text).size().x + 2.0 * ui.spacing().button_padding.x + 2.0).sum();
    (words + ui.spacing().item_spacing.x * names.len().saturating_sub(1) as f32).ceil()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rows_columns_stand_at_the_right_and_the_name_has_the_rest() {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 40.0));
        let (name, cols) = rooms(rect, &[Col("Size", "", 60.0), Col("", "", 150.0)]);
        assert_eq!((cols[1].right(), cols[1].width(), cols[0].right()), (390.0, 150.0, 232.0));
        assert_eq!((name.left(), name.right()), (10.0, 164.0));
        // Narrower than its columns: the name keeps some room, and nothing panics.
        let (name, _) = rooms(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(100.0, 40.0)), &[Col("", "", 150.0)]);
        assert!(name.width() >= 24.0);
    }

    #[test]
    fn a_long_name_takes_two_lines_and_no_row_is_taller_than_another() {
        let ctx = egui::Context::default();
        let mut heights = Vec::new();
        for _ in 0..2 {
            heights.clear();
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(300.0);
                for name in ["Short", "A very long archive name that would need five or six lines if every word of it were shown here-47676-1-0-1766000000.7z"] {
                    let words = Words { name, ..Default::default() };
                    let shown = cut(ui, name, egui::TextStyle::Body, Color32::WHITE, 180.0, 2);
                    assert!(shown.rows.len() <= 2, "{name}");
                    let resp = row(ui, name, (false, false), Sense::click(), &[Col("", "", 80.0)], &words, |_, ui| {
                        ui.add(theme::button(theme::Kind::Regular, "Go"));
                    });
                    heights.push(resp.rect.height());
                }
            });
            out.textures_delta.clear();
        }
        assert_eq!(heights[0], heights[1]);
    }
}
