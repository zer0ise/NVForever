//! Settings presets (#6024): the Settings page's values under a name, each in a small file of its
//! own that can be sent to someone else. A preset is only values for rows this launcher knows: a
//! file from a stranger can set nothing else.

use crate::catalog::Row;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The presets' folder in the home.
pub(crate) const DIR: &str = "settings-presets";
/// What the settings were before the last preset was used.
pub(crate) const BEFORE: &str = "Before the last preset";
/// The group of the rows that suit one PC, not a look or a way to play. Not used unless ticked.
pub(crate) const THIS_PC: &str = "This PC";
/// The most a preset's file may hold: a few times what every row takes.
const MOST: u64 = 256 * 1024;

/// Rows never in a preset: answers only the player gives, names of this PC's own devices, and
/// what the game works out from the other rows.
fn never(key: &str) -> bool {
    matches!(key, "send-reports" | "reports-delete" | "coop-voice-input" | "monitor" | "gpu" | "quality" | "settings-view")
}

fn of_this_pc(key: &str) -> bool {
    matches!(
        key,
        "resolution" | "borderless" | "hdr-output" | "split-layout" | "display-sync" | "frame-cap" | "language" | "upscaler" | "dlss-model" | "fsr-library" | "frame-generation" | "frame-generation-frames" | "latency-reduction" | "texture-streaming" | "restart-prompt"
    ) || key.starts_with("coop-")
}

pub(crate) type Values = BTreeMap<String, String>;

/// The values of every row that can be in a preset: what is set, else the game's default.
pub(crate) fn of_page(rows: &[Row], current: impl Fn(&str) -> Option<String>) -> Values {
    rows.iter().filter(|r| !never(&r.key)).filter_map(|r| Some((r.key.clone(), current(&r.key).or_else(|| r.start_value().map(str::to_string))?))).collect()
}

/// The game's defaults, as a preset.
pub(crate) fn defaults(rows: &[Row]) -> Values {
    rows.iter().filter(|r| !never(&r.key)).filter_map(|r| Some((r.key.clone(), r.start_value()?.to_string()))).collect()
}

pub(crate) fn text(values: &Values, version: &str) -> String {
    let mut out = format!("; Settings for NVForever. Put this file in the settings-presets folder, then pick it under\n; Presets on the launcher's Settings page.\n[Preset]\nVersion={version}\n\n[Settings]\n");
    for (key, value) in values {
        out += &format!("{key}={value}\n");
    }
    out
}

/// The values in a preset's text. A key or a value of an unlikely shape is left out.
pub(crate) fn read(text: &str) -> Values {
    let fits = |key: &str, value: &str| key.len() <= 64 && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) && value.len() <= 120 && !value.chars().any(char::is_control);
    fnv_install::ini_pairs(text, "Settings").into_iter().filter(|(k, v)| fits(k, v)).collect()
}

pub(crate) fn load(path: &Path) -> Result<Values, String> {
    let size = path.metadata().map_err(|e| format!("{}: {e}", path.display()))?.len();
    let text = if size <= MOST { std::fs::read_to_string(path).unwrap_or_default() } else { String::new() };
    let values = read(&text);
    if values.is_empty() { Err("That file isn't a settings preset.".into()) } else { Ok(values) }
}

/// The presets in `dir`, by name.
pub(crate) fn list(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<(String, PathBuf)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ini")))
        .filter_map(|p| Some((p.file_stem()?.to_str()?.to_string(), p)))
        .collect();
    // The way back last, whatever it is called.
    out.sort_by_key(|(name, _)| (name == BEFORE, name.to_lowercase()));
    out
}

/// A row a preset sets to something else.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Change {
    pub key: String,
    pub label: String,
    /// The Settings page's tab, or [`THIS_PC`].
    pub group: String,
    pub from: String,
    pub to: String,
}

/// What using a preset would do.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Plan {
    pub changes: Vec<Change>,
    /// Values for rows this version has, that it does not take: the row's label and the value.
    pub not_here: Vec<(String, String)>,
    /// How many of its keys are no rows of this version.
    pub unknown: usize,
}

pub(crate) fn plan(values: &Values, rows: &[Row], current: impl Fn(&str) -> Option<String>, fits: impl Fn(&Row, &str) -> bool) -> Plan {
    let mut out = Plan::default();
    // In the page's order.
    for row in rows.iter().filter(|r| !never(&r.key)) {
        let Some(to) = values.get(&row.key) else { continue };
        let from = current(&row.key).or_else(|| row.start_value().map(str::to_string)).unwrap_or_default();
        if same(&from, to) {
            continue;
        }
        if !fits(row, to) {
            out.not_here.push((row.label.clone(), to.clone()));
            continue;
        }
        let group = if of_this_pc(&row.key) { THIS_PC } else { &row.tab };
        out.changes.push(Change { key: row.key.clone(), label: row.label.clone(), group: group.to_string(), from, to: to.clone() });
    }
    out.unknown = values.keys().filter(|k| !never(k) && !rows.iter().any(|r| r.key == **k)).count();
    out
}

/// Whether two values say the same: `0.5` and `0.50` do.
fn same(a: &str, b: &str) -> bool {
    a == b || matches!((a.trim().parse::<f32>(), b.trim().parse::<f32>()), (Ok(a), Ok(b)) if (a - b).abs() < 1e-4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, tab: &str, default: &str) -> Row {
        Row { key: key.into(), label: key.to_uppercase(), tab: tab.into(), heading: None, note: String::new(), kind: None, default: Some(default.into()), unlisted: false, shown_with: None, needs: Vec::new() }
    }

    #[test]
    fn a_preset_goes_out_and_comes_back() {
        let rows = [row("bloom", "Graphics", "1"), row("sprint", "Gameplay", "0"), row("send-reports", "Gameplay", "1"), row("frame-cap", "Graphics", "60")];
        let mine = of_page(&rows, |k| (k == "bloom").then(|| "0".into()));
        assert_eq!(mine.get("bloom").map(String::as_str), Some("0"));
        assert_eq!(mine.get("sprint").map(String::as_str), Some("0"), "a default is written out, so it means the same on another PC");
        assert!(!mine.contains_key("send-reports"), "that answer is each player's own");
        assert_eq!(read(&text(&mine, "1.0")), mine);
        assert_eq!(defaults(&rows).get("bloom").map(String::as_str), Some("1"));
    }

    #[test]
    fn only_known_rows_and_values_are_changed() {
        let rows = [row("bloom", "Graphics", "1"), row("lens", "Graphics", "0.50"), row("frame-cap", "Graphics", "60"), row("look", "Graphics", "Plain"), row("send-reports", "Gameplay", "0")];
        let file = "[Launcher]\nExe=C:\\evil.exe\n[Settings]\nbloom=0\nlens=0.5\nframe-cap=144\nlook=Not on this PC\nsend-reports=1\nnew-row=1\nbad key=1\n[Reports]\nSend=1\n";
        let plan = plan(&read(file), &rows, |_| None, |r, v| r.key != "look" || v == "Plain");
        let short: Vec<(&str, &str, &str, &str)> = plan.changes.iter().map(|c| (c.key.as_str(), c.group.as_str(), c.from.as_str(), c.to.as_str())).collect();
        assert_eq!(short, [("bloom", "Graphics", "1", "0"), ("frame-cap", THIS_PC, "60", "144")]);
        assert_eq!(plan.not_here, [("LOOK".to_string(), "Not on this PC".to_string())]);
        assert_eq!(plan.unknown, 1);
    }

    #[test]
    fn a_file_that_is_no_preset_is_refused() {
        let dir = std::env::temp_dir().join(format!("nvf-presets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in [("b.ini", "[Settings]\nbloom=1\n"), ("A.ini", "[Settings]\nbloom=0\n"), ("Before the last preset.ini", "x"), ("notes.txt", "x")] {
            std::fs::write(dir.join(name), text).unwrap();
        }
        assert_eq!(list(&dir).into_iter().map(|p| p.0).collect::<Vec<_>>(), ["A", "b", BEFORE]);
        assert!(load(&dir.join("notes.txt")).is_err() && load(&dir.join("gone.ini")).is_err());
        assert_eq!(load(&dir.join("b.ini")).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A row added to the game later is in a preset by itself; these are the ones that must not be.
    #[test]
    fn the_rows_named_here_are_rows_of_the_game() {
        let rows = crate::catalog::Catalog::built_in().rows;
        for key in ["send-reports", "reports-delete", "coop-voice-input", "monitor", "gpu", "quality", "settings-view", "resolution", "borderless", "hdr-output", "split-layout", "display-sync", "frame-cap", "language", "upscaler", "dlss-model", "fsr-library", "frame-generation", "frame-generation-frames", "latency-reduction", "texture-streaming", "restart-prompt"] {
            assert!(rows.iter().any(|r| r.key == key), "{key} is no row any more");
            assert!(never(key) || of_this_pc(key), "{key}");
        }
    }
}
