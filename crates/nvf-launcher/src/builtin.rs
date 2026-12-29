//! "Built-in Plugins", the first thing in the Mods page's Resources tab: the script extender
//! plugins of the original game that NVForever does the work of itself, so a player who reads
//! "requires JIP LN" on a mod's page sees that there is nothing to install, and how much of
//! each is built. The counts are made by build.rs from the function lists the engine's own
//! review keeps, so they are those of the build the launcher came with.

use crate::theme;
use eframe::egui::{self, RichText};
use std::sync::OnceLock;

/// `origin`, implemented, partial, stub and all, a line each (build.rs `builtin_counts`).
const COUNTS: &str = include_str!(concat!(env!("OUT_DIR"), "/builtin_plugins.tsv"));

/// The plugins shown: the origin in `schemas/script/functions.json`, the name on its mod page
/// and, on hover, what it gave the original game (our words).
const PLUGINS: &[(&str, &str, &str)] = &[
    ("NVSE", "xNVSE", "The script extender the others build on"),
    ("JIP", "JIP LN NVSE", "Hundreds of extra script functions"),
    ("JohnnyGuitar", "JohnnyGuitar NVSE", "More script functions and events"),
    ("ShowOff", "ShowOff xNVSE", "More script functions and events"),
    ("SUP", "SUP NVSE", "More script functions"),
    ("kNVSE", "kNVSE Animation Plugin", "Animations for one weapon or person"),
    ("ITR", "ITR NVSE", "More script functions"),
    ("LU", "Lutana NVSE", "Now part of JIP LN"),
    ("Anh", "AnhNVSE", "More script functions"),
    ("CacheUI", "CacheUI", "Menu functions for scripts"),
    ("NX", "NX (NVSE Extender)", "Extra data kept by scripts"),
    ("JIPPPLN", "JIP PP LN", "More script functions"),
];

const SUMMARY: &str = "xNVSE, JIP LN, JohnnyGuitar, kNVSE and more. You don't need to install these.";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Count {
    working: u32,
    partly: u32,
    not_yet: u32,
    all: u32,
}

fn parse(text: &str, origin: &str) -> Option<Count> {
    let line = text.lines().find(|l| l.split('\t').next() == Some(origin))?;
    let n: Vec<u32> = line.split('\t').skip(1).map(|v| v.parse().ok()).collect::<Option<_>>()?;
    let [working, partly, not_yet, all] = n[..] else { return None };
    Some(Count { working, partly, not_yet, all })
}

/// The rows of the list, in the order shown.
fn rows() -> &'static [(&'static str, &'static str, Count)] {
    static ROWS: OnceLock<Vec<(&'static str, &'static str, Count)>> = OnceLock::new();
    ROWS.get_or_init(|| PLUGINS.iter().filter_map(|&(origin, name, what)| Some((name, what, parse(COUNTS, origin)?))).collect())
}

const INTRO: &str = "The plugins below are included in NVForever. The table tracks the number of functions currently replicated.";

/// The table's headings, and what each says on hover.
const HEADS: [(&str, &str); 5] = [
    ("Plugin", ""),
    ("Working", "Replicated in full"),
    ("Partly", "Replicated with something missing: a mod that uses one may not work fully"),
    ("Not yet", "Known, but does nothing: a mod that uses one may not work fully"),
    ("Total", "Every function the plugin has. The ones in no other column are still being checked, or left out on purpose"),
];

/// Not script extender plugins, or no functions to count, and nothing to install either.
const NATIVE: &[&str] = &["lStewieAl's Tweaks", "4GB Patcher", "NVAC", "NVTF"];

/// A heading of the section: bold, two points over the text's size.
pub(crate) fn title(text: &str) -> RichText {
    RichText::new(text).font(crate::fonts::title(BODY_PLUS)).color(theme::p().accent_text)
}

/// The launcher's text size and two more.
const BODY_PLUS: f32 = 17.0;

/// One line of the table, `width` wide: the first cell at the left, the others centred in equal
/// columns. The cells' rectangles come back for their hover text.
fn line(ui: &mut egui::Ui, width: f32, name_w: f32, cells: [&str; 5], font: &egui::FontId, colour: egui::Color32, fill: Option<egui::Color32>) -> [egui::Response; 5] {
    let height = ui.fonts_mut(|f| f.row_height(font)) + 6.0;
    let (rect, row) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, 0.0, fill);
    }
    let each = (width - name_w) / 4.0;
    std::array::from_fn(|i| {
        let left = if i == 0 { rect.left() } else { rect.left() + name_w + each * (i as f32 - 1.0) };
        let cell = egui::Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(if i == 0 { name_w } else { each }, height));
        let (at, align) = if i == 0 { (cell.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER) } else { (cell.center(), egui::Align2::CENTER_CENTER) };
        ui.painter().with_clip_rect(cell.intersect(ui.clip_rect())).text(at, align, cells[i], font.clone(), colour);
        ui.interact(cell, row.id.with(i), egui::Sense::hover())
    })
}

/// The least a number's column is wide, for its heading.
const NUMBER_W: f32 = 58.0;

/// The table, as wide as the sentence over it, but never narrower than its words need.
fn table(ui: &mut egui::Ui, width: f32) {
    let small = egui::TextStyle::Small.resolve(ui.style());
    let body = egui::TextStyle::Body.resolve(ui.style());
    ui.spacing_mut().item_spacing.y = 0.0;
    let longest = PLUGINS.iter().map(|(_, name, _)| ui.painter().layout_no_wrap(name.to_string(), body.clone(), theme::p().text).size().x).fold(0.0, f32::max) + 16.0;
    let name_w = longest.max(width * 0.4);
    let width = width.max(name_w + 4.0 * NUMBER_W);
    let heads = line(ui, width, name_w, HEADS.map(|(name, _)| name), &small, ui.visuals().strong_text_color(), None);
    for (head, (_, tip)) in heads.into_iter().zip(HEADS) {
        if !tip.is_empty() {
            head.on_hover_text(tip);
        }
    }
    for (i, (name, what, n)) in rows().iter().enumerate() {
        let numbers = [n.working, n.partly, n.not_yet, n.all].map(|v| v.to_string());
        let cells = [*name, &numbers[0], &numbers[1], &numbers[2], &numbers[3]];
        let [first, ..] = line(ui, width, name_w, cells, &body, theme::p().text, (i % 2 == 0).then_some(theme::p().card));
        first.on_hover_text(*what);
    }
}

/// The section, open or closed as `open` says. True when its heading was clicked.
pub(crate) fn show(ui: &mut egui::Ui, open: bool) -> bool {
    let weak = |t: &str| RichText::new(t).small().color(theme::p().weak);
    let heading = title("Built-in Plugins");
    if !open {
        let head = egui::CollapsingHeader::new(heading).id_salt("builtin-plugins").open(Some(false)).show(ui, |_| {});
        ui.label(weak(SUMMARY));
        return head.header_response.clicked();
    }
    let head = egui::CollapsingHeader::new(heading).id_salt("builtin-plugins").open(Some(true)).show(ui, |ui| {
        let room = ui.available_width();
        let width = ui.label(weak(INTRO)).rect.width().min(room);
        ui.add_space(4.0);
        egui::ScrollArea::horizontal().id_salt("builtin-table").show(ui, |ui| table(ui, width));
        ui.add_space(12.0);
        ui.label(title("Additionally Native to NVForever"));
        for name in NATIVE {
            ui.label(*name);
        }
    });
    head.header_response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(open: bool) -> String {
        fn text(s: &egui::Shape, out: &mut String) {
            match s {
                egui::Shape::Text(t) => {
                    out.push_str(t.galley.text());
                    out.push('\n');
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| text(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut all = String::new();
        // Several frames: the heading opens over a moment.
        for i in 0..30 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 1400.0))),
                time: Some(i as f64 * 0.1),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                assert!(!show(ui, open), "nothing was clicked");
            });
            out.textures_delta.clear();
            all.clear();
            out.shapes.iter().for_each(|s| text(&s.shape, &mut all));
        }
        all
    }

    #[test]
    fn every_plugin_listed_has_counts_that_add_up() {
        assert_eq!(rows().len(), PLUGINS.len(), "an origin is not in the function list any more");
        for (name, _, n) in rows() {
            assert!(n.working + n.partly > 0, "{name}: {n:?}");
            assert!(n.working + n.partly + n.not_yet <= n.all, "{name}: {n:?}");
        }
    }

    #[test]
    fn a_line_that_is_missing_or_broken_gives_no_row() {
        assert_eq!(parse("A\t1\t2\t3\t9\n", "A"), Some(Count { working: 1, partly: 2, not_yet: 3, all: 9 }));
        assert_eq!(parse("A\t1\t2\t3\t9\n", "B"), None);
        assert_eq!(parse("A\t1\tx\t3\t9\n", "A"), None);
        assert_eq!(parse("A\t1\t2\n", "A"), None);
    }

    #[test]
    fn closed_it_says_nothing_needs_installing_and_open_it_lists_them() {
        let closed = drawn(false);
        assert!(closed.contains("Built-in Plugins") && closed.contains(SUMMARY), "{closed}");
        assert!(!closed.contains("Working"), "{closed}");
        let open = drawn(true);
        for (_, name, _) in PLUGINS {
            assert!(open.contains(name), "{name} is missing:\n{open}");
        }
        assert!(open.contains("Working") && open.contains("Not yet") && open.contains(INTRO), "{open}");
        for name in NATIVE {
            assert!(open.contains(name), "{name} is missing:\n{open}");
        }
    }
}
