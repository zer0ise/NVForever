//! "Built-in plugins", the first thing in the Mods page's Resources tab: the script extender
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

/// The section, open or closed as `open` says. True when its heading was clicked.
pub(crate) fn show(ui: &mut egui::Ui, open: bool) -> bool {
    let weak = |t: &str| RichText::new(t).small().color(theme::p().weak);
    let title = RichText::new("Built-in plugins").color(theme::p().accent_text);
    if !open {
        let head = egui::CollapsingHeader::new(title).id_salt("builtin-plugins").open(Some(false)).show(ui, |_| {});
        ui.label(weak(SUMMARY));
        return head.header_response.clicked();
    }
    let head = egui::CollapsingHeader::new(title).id_salt("builtin-plugins").open(Some(true)).show(ui, |ui| {
        ui.label(weak("You don't need to install these: NVForever does their work itself. The numbers are the script functions of each."));
        ui.add_space(4.0);
        egui::Grid::new("builtin-plugins-grid").striped(true).num_columns(5).spacing([16.0, 4.0]).show(ui, |ui| {
            for (name, tip) in [
                ("Plugin", ""),
                ("Working", "Built"),
                ("Partly", "Built, with something missing"),
                ("Not yet", "Known, but does nothing"),
                ("All", "The rest are still being checked, or left out on purpose"),
            ] {
                let l = ui.label(RichText::new(name).small().strong());
                if !tip.is_empty() {
                    l.on_hover_text(tip);
                }
            }
            ui.end_row();
            for (name, what, n) in rows() {
                // One line each: the grid would squeeze a name that wraps into its narrowest shape.
                ui.add(egui::Label::new(*name).extend()).on_hover_text(*what);
                for v in [n.working, n.partly, n.not_yet, n.all] {
                    ui.label(v.to_string());
                }
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        ui.label(weak("lStewieAl's Tweaks: options rather than functions. The ones NVForever has are in Settings, under Tweaks."));
        ui.label(weak("4GB Patcher, NVAC and NVTF: not needed either. They fix the original game's program, which NVForever does not run."));
        ui.label(weak("A mod that uses a function marked Partly or Not yet may not work fully."));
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
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(560.0, 1400.0))),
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
        assert!(closed.contains("Built-in plugins") && closed.contains(SUMMARY), "{closed}");
        assert!(!closed.contains("Working"), "{closed}");
        let open = drawn(true);
        for (_, name, _) in PLUGINS {
            assert!(open.contains(name), "{name} is missing:\n{open}");
        }
        assert!(open.contains("Working") && open.contains("Not yet"), "{open}");
    }
}
