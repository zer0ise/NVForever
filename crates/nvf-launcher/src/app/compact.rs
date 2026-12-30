//! Compact view (`[Launcher] Compact`): thin rows in the lists, the left column as icons, and a
//! slim bar at the bottom. The bar can be dragged in both views, and each keeps its own height.

use super::*;

/// The left column's width with icons only.
pub(super) const NAV_COMPACT_W: f32 = 56.0;
/// A list row's cells in the compact view.
const ROW: f32 = 16.0;
/// Below this a big button has one line, not two.
pub(super) const ONE_LINE: f32 = 34.0;

/// The bottom bar's key in the INI, its height at first and its least height.
fn bar(compact: bool) -> (&'static str, f32, f32) {
    if compact { ("BottomBarCompact", 38.0, 34.0) } else { ("BottomBar", skin_paint::BAR_DEFAULT, 48.0) }
}

/// The bar's height in a view, as the INI has it.
fn bar_from_ini(ini: &str, compact: bool) -> f32 {
    let (key, first, least) = bar(compact);
    ini_get(ini, LAUNCHER, key).and_then(|s| s.trim().parse::<f32>().ok()).filter(|h| h.is_finite()).unwrap_or(first).clamp(least, 160.0)
}

/// Sets a list's rows close together. For the `ui` the rows are drawn in.
pub(super) fn thin_rows(ui: &mut egui::Ui) {
    let spacing = ui.spacing_mut();
    spacing.item_spacing.y = 1.0;
    spacing.interact_size.y = ROW;
    if let Some(body) = ui.style_mut().text_styles.get_mut(&egui::TextStyle::Body) {
        body.size = body.size.min(13.0);
    }
}

/// How tall a list row's cells are in `ui`.
pub(super) fn cell_h(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y.min(18.0)
}

impl App {
    /// Reads the view and its bar's height from the INI.
    pub(super) fn read_view(&mut self) {
        self.compact = self.launcher_flag("Compact", false);
        self.wrap_notes = self.launcher_flag("WrapNotes", false);
        self.bar_h = bar_from_ini(&self.ini_text, self.compact);
    }

    pub(super) fn compact_button(&mut self, ui: &mut egui::Ui) {
        let on = self.compact;
        let word = RichText::new(if on { "Compact: on" } else { "Compact: off" }).small();
        let button = if on { theme::selectable(theme::Kind::Regular, true, word) } else { theme::button(theme::Kind::Regular, word) };
        if ui.add(button).on_hover_text(if on { "On. Click for the full view." } else { "Off. Click for thin rows, a left column of icons and a slim Play bar." }).clicked() {
            self.set_launcher_key("Compact", if on { "0" } else { "1" });
            self.read_view();
            // The rows have other heights now.
            self.mod_row_h = [0.0; 2];
            self.plugin_row_h.clear();
        }
    }

    /// The bar's top edge, `grip`: a drag sets its height, a double-click puts it back. `shown` is how
    /// high the bar is, and `style` how high the style in use makes it.
    pub(super) fn drag_bar(&mut self, grip: &egui::Response, shown: f32, style: Option<f32>) {
        let (key, first, least) = bar(self.compact);
        let up = -grip.drag_delta().y;
        if grip.dragged() && up != 0.0 {
            self.bar_h = if self.compact { (shown + up).clamp(least, 160.0) } else { skin_paint::dragged(shown, up, style) };
        }
        if grip.double_clicked() {
            self.bar_h = first;
        }
        if grip.double_clicked() || grip.drag_stopped() {
            self.set_launcher_key(key, &format!("{:.0}", self.bar_h));
        }
    }
}

/// The left column's button with a drawing for its name, which is in the tooltip.
pub(super) fn nav_icon(ui: &mut egui::Ui, name: &str, on: bool) -> egui::Response {
    let ink = if on { theme::p().gold } else { theme::p().text };
    let button = theme::button(theme::Kind::Tab, "")
        .on(on)
        .ink(ink)
        .min_size(Vec2::new(ui.available_width(), 36.0))
        .fill(if on { theme::p().selected } else { theme::p().button })
        .stroke(Stroke::new(1.0, if on { theme::p().gold_dim } else { theme::p().line }));
    let r = ui.add(button);
    if on {
        theme::glow(ui.painter(), r.rect);
    }
    draw(ui.painter(), r.rect.center(), name, ink);
    r.on_hover_text(name)
}

/// The drawing for a button of the left column, about 18 points wide. The fonts have no such
/// signs, so they are painted.
fn draw(p: &egui::Painter, c: egui::Pos2, name: &str, ink: Color32) {
    let line = Stroke::new(1.6, ink);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    let path = |points: &[(f32, f32)], closed: bool| {
        let points: Vec<egui::Pos2> = points.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(if closed { egui::Shape::closed_line(points, line) } else { egui::Shape::line(points, line) });
    };
    match name {
        "HOME" => {
            path(&[(-9.0, 0.0), (0.0, -8.0), (9.0, 0.0)], false);
            path(&[(-6.0, -2.0), (-6.0, 8.0), (6.0, 8.0), (6.0, -2.0)], false);
        }
        // Three sliders.
        "SETTINGS" => {
            for (y, knob) in [(-6.0, 3.0), (0.0, -4.0), (6.0, 1.0)] {
                path(&[(-8.0, y), (8.0, y)], false);
                p.circle_filled(at(knob, y), 2.8, ink);
            }
        }
        // A list with ticks.
        "MODS" => {
            for y in [-6.0, 0.0, 6.0] {
                p.rect_filled(egui::Rect::from_center_size(at(-6.5, y), Vec2::splat(3.4)), 0.0, ink);
                path(&[(-2.0, y), (8.5, y)], false);
            }
        }
        "CODE MODS" => {
            path(&[(-4.0, -6.0), (-9.0, 0.0), (-4.0, 6.0)], false);
            path(&[(4.0, -6.0), (9.0, 0.0), (4.0, 6.0)], false);
            path(&[(2.0, -7.0), (-2.0, 7.0)], false);
        }
        "GAME FOLDER" => path(&[(-9.0, 7.0), (-9.0, -6.0), (-3.0, -6.0), (-1.0, -3.0), (9.0, -3.0), (9.0, 7.0)], true),
        // Two people.
        "CO-OP" => {
            for x in [-4.5, 4.5] {
                p.circle_stroke(at(x, -4.0), 2.8, line);
                path(&[(x - 4.0, 7.0), (x - 3.0, 2.0), (x + 3.0, 2.0), (x + 4.0, 7.0)], false);
            }
        }
        "BENCHMARK" => {
            for (x, top) in [(-6.0, 2.0), (0.0, -3.0), (6.0, -8.0)] {
                p.rect_filled(egui::Rect::from_min_max(at(x - 2.0, top), at(x + 2.0, 8.0)), 0.0, ink);
            }
        }
        // A globe.
        "WEBSITE" => {
            p.circle_stroke(c, 8.5, line);
            path(&[(-8.5, 0.0), (8.5, 0.0)], false);
            path(&[(0.0, -8.5), (-4.0, -4.0), (-4.0, 4.0), (0.0, 8.5), (4.0, 4.0), (4.0, -4.0)], true);
        }
        // A branch in the source.
        "GITHUB" => {
            path(&[(-5.0, -4.5), (-5.0, 4.5)], false);
            path(&[(5.0, -4.5), (5.0, 0.0), (-5.0, 2.5)], false);
            for (x, y) in [(-5.0, -6.5), (-5.0, 6.5), (5.0, -6.5)] {
                p.circle_filled(at(x, y), 2.6, ink);
            }
        }
        // An i in a ring.
        "INTRODUCTION" => {
            p.circle_stroke(c, 8.5, line);
            p.circle_filled(at(0.0, -4.0), 1.4, ink);
            path(&[(0.0, -1.0), (0.0, 5.0)], false);
        }
        // A page with no drawing yet has its first letter.
        _ => {
            p.text(c, egui::Align2::CENTER_CENTER, name.chars().take(1).collect::<String>(), crate::fonts::title(16.0), ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_view_keeps_its_own_bar() {
        let ini = "[Launcher]\nBottomBar=113\nBottomBarCompact=44\n";
        assert_eq!((bar_from_ini(ini, false), bar_from_ini(ini, true)), (113.0, 44.0));
        assert_eq!((bar_from_ini("", false), bar_from_ini("", true)), (56.0, 38.0));
        let odd = "[Launcher]\nBottomBar=5\nBottomBarCompact=NaN\n";
        assert_eq!((bar_from_ini(odd, false), bar_from_ini(odd, true)), (48.0, 38.0));
    }

    #[test]
    fn every_page_has_a_drawing() {
        // The drawings go by the name on the button: one renamed would fall back to a letter.
        let drawn = ["HOME", "SETTINGS", "MODS", "CODE MODS", "GAME FOLDER", "CO-OP", "BENCHMARK"];
        assert_eq!(nav_pages().iter().map(|(_, name)| *name).collect::<Vec<_>>(), drawn);
    }
}
