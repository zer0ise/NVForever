//! What a mod is, worked out from its files: texture, model, animation and so on. The mod list
//! shows these as the mod's tags until the player saves tags of their own (`mod-tags.txt`),
//! which then stand in their place.

use crate::theme::{self, Palette};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// The types, in the order a tie is shown. `plugin` is only for a mod that holds nothing else.
pub const TYPES: &[&str] = &["model", "texture", "animation", "sound", "ui", "script", "video", "plugin"];

/// Tags a mod's files cannot tell, offered in the Tags window for one click.
pub const OFFERED: &[&str] = &["fixes", "weather", "lighting", "patch", "place", "gameplay", "weapon", "armour", "people", "creature"];

/// The type of one file, by its path below Data (either slash, any case), or `None` for a file
/// that says nothing about the mod (a readme, a setting, a switched-off `.hidden` file).
pub fn file_type(path: &str) -> Option<&'static str> {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    let (_, ext) = name.rsplit_once('.')?;
    if path.starts_with("nvse/") {
        let script = path.starts_with("nvse/plugins/scripts/") || path.starts_with("nvse/user_defined_functions/");
        return (script && matches!(ext, "txt" | "gek")).then_some("script");
    }
    if path.starts_with("textures/interface/") && ext == "dds" {
        return Some("ui");
    }
    match ext {
        "dds" => Some("texture"),
        "nif" | "egm" | "egt" | "tri" => Some("model"),
        "kf" => Some("animation"),
        "json" if path.starts_with("meshes/animgroupoverride/") => Some("animation"),
        "wav" | "ogg" | "mp3" | "lip" => Some("sound"),
        "xml" if path.starts_with("menus/") => Some("ui"),
        "bik" => Some("video"),
        "esp" | "esm" => Some("plugin"),
        _ => None,
    }
}

/// The types of a mod's files, the one with the most files first.
fn ranked<'a>(files: impl Iterator<Item = &'a str>) -> Vec<(&'static str, usize)> {
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for kind in files.filter_map(file_type) {
        *counts.entry(kind).or_default() += 1;
    }
    counts.into_iter().collect()
}

/// The types in the archive at `path`, by its file table alone. Kept by the archive's size and
/// time, since the mod folders are read again each time the window gets focus.
fn archive_types(path: &Path) -> Vec<(&'static str, usize)> {
    type Known = HashMap<PathBuf, ((u64, Option<SystemTime>), Vec<(&'static str, usize)>)>;
    static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
    let Ok(meta) = std::fs::metadata(path) else { return Vec::new() };
    let stamp = (meta.len(), meta.modified().ok());
    let known = KNOWN.get_or_init(Default::default);
    if let Some((was, types)) = known.lock().ok().as_ref().and_then(|k| k.get(path)) {
        if *was == stamp {
            return types.clone();
        }
    }
    // An archive that cannot be read says nothing: the game's own start reports it.
    let types = fnv_bsa::Archive::open(path).map(|archive| {
        let names: Vec<String> = archive.entries().map(|e| e.path()).collect();
        ranked(names.iter().map(String::as_str))
    });
    let types = types.unwrap_or_default();
    if let Ok(mut known) = known.lock() {
        known.insert(path.to_path_buf(), (stamp, types.clone()));
    }
    types
}

/// The types of the mod in `folder`, most files first: its loose files (`mod_file_keys`) and
/// what its archives hold. Then what its plugins are about, when their records tell: weather,
/// lighting, or a patch for another mod.
pub fn mod_types(folder: &Path, files: &[String]) -> Vec<&'static str> {
    let root = if folder.join("Data").is_dir() { folder.join("Data") } else { folder.to_path_buf() };
    let mut all = ranked(files.iter().map(String::as_str));
    for file in files.iter().filter(|f| f.ends_with(".bsa") && !f.contains('/')) {
        for (kind, n) in archive_types(&root.join(file)) {
            match all.iter_mut().find(|(k, _)| *k == kind) {
                Some((_, sum)) => *sum += n,
                None => all.push((kind, n)),
            }
        }
    }
    let mut about: Vec<&'static str> = Vec::new();
    for file in files.iter().filter(|f| !f.contains('/') && (f.ends_with(".esp") || f.ends_with(".esm"))) {
        if let Some(kind) = crate::plugin_facts::read(&root.join(file)).and_then(|facts| facts.kind()).filter(|k| !about.contains(k)) {
            about.push(kind);
        }
    }
    if all.len() + about.len() > 1 {
        all.retain(|(kind, _)| *kind != "plugin");
    }
    all.sort_by_key(|(kind, n)| (std::cmp::Reverse(*n), TYPES.iter().position(|t| t == kind)));
    all.into_iter().map(|(kind, _)| kind).chain(about).collect()
}

/// Whether two tag lists name the same tags, whatever their order and case.
pub fn same_tags(a: &[String], b: &[&str]) -> bool {
    a.len() == b.len() && a.iter().all(|tag| b.iter().any(|other| other.eq_ignore_ascii_case(tag)))
}

/// Whether `tag` is one the launcher has itself: a type, or one of [`OFFERED`].
pub fn built_in(tag: &str) -> bool {
    TYPES.iter().chain(OFFERED).chain(&["root", "ini", "engine"]).any(|t| t.eq_ignore_ascii_case(tag))
}

/// The player's own tags: the saved list (`text`, one a line) and any that a mod carries, by
/// name, each once whatever its case.
pub fn user_tags(text: &str, mods: &HashMap<String, Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let saved = text.lines().map(|l| l.trim_start_matches('\u{feff}').trim());
    for tag in saved.chain(mods.values().flatten().map(String::as_str)) {
        if !tag.is_empty() && !built_in(tag) && !out.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            out.push(tag.to_string());
        }
    }
    out.sort_by_key(|t| t.to_lowercase());
    out
}

/// Renames `from` to `to` in a list of tags, or takes it out when there is no `to`. A name the
/// list has already is kept once. True when the list changed.
pub fn retag(tags: &mut Vec<String>, from: &str, to: Option<&str>) -> bool {
    let Some(at) = tags.iter().position(|t| t.eq_ignore_ascii_case(from)) else { return false };
    tags.remove(at);
    if let Some(to) = to {
        if !tags.iter().any(|t| t.eq_ignore_ascii_case(to)) {
            tags.insert(at.min(tags.len()), to.to_string());
        }
    }
    true
}

/// A tag as typed, or why it cannot be one: the files keep tags between commas and tabs.
pub fn checked(tag: &str) -> Result<String, String> {
    let tag = tag.trim();
    if tag.is_empty() {
        return Err("Type a name for the tag.".into());
    }
    if tag.contains([',', '\t', '\n', '\r']) {
        return Err("A tag cannot have a comma in it.".into());
    }
    Ok(tag.to_string())
}

/// A tag's own colour, moved towards the theme's text until it reads on a row, plain or picked.
/// A tag of the player's own wording is in the theme's dim text.
fn colour(tag: &str, p: &Palette) -> Color32 {
    let (r, g, b) = match tag.to_ascii_lowercase().as_str() {
        "texture" => (0x6F, 0xB7, 0xE8),
        "model" => (0xE0, 0xA4, 0x5C),
        "animation" => (0xC3, 0x92, 0xE6),
        "sound" => (0x6C, 0xCB, 0xA8),
        "ui" => (0xE6, 0x8F, 0xB4),
        "script" => (0xB9, 0xCB, 0x62),
        "video" => (0xD9, 0x8A, 0x7A),
        _ => return p.weak,
    };
    let mix = |from: u8, to: u8, k: f32| (f32::from(from) + (f32::from(to) - f32::from(from)) * k).round() as u8;
    let steps = (0..=10u8).map(|i| {
        let k = f32::from(i) / 10.0;
        Color32::from_rgb(mix(r, p.text.r(), k), mix(g, p.text.g(), k), mix(b, p.text.b(), k))
    });
    let reads = |c: &Color32| [p.card, p.selected].iter().all(|back| theme::contrast(*c, *back) >= crate::readable::TEXT);
    steps.into_iter().find(reads).unwrap_or(p.text)
}

/// The colours the player gave tags, by the tag in lower case.
pub type Colours = HashMap<String, [u8; 3]>;

/// The colour file: `tag<TAB>RRGGBB` a line. A line that is not one is skipped.
pub fn read_colours(text: &str) -> Colours {
    let line = |l: &str| {
        let (tag, hex) = l.trim_start_matches('\u{feff}').split_once('\t')?;
        let hex = hex.trim();
        let n = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6)?;
        let tag = tag.trim().to_lowercase();
        (!tag.is_empty()).then_some((tag, [(n >> 16) as u8, (n >> 8) as u8, n as u8]))
    };
    text.lines().filter_map(line).collect()
}

pub fn colours_text(colours: &Colours) -> String {
    let mut lines: Vec<String> = colours.iter().map(|(tag, [r, g, b])| format!("{tag}\t{r:02X}{g:02X}{b:02X}\n")).collect();
    lines.sort();
    lines.concat()
}

/// The colour a tag is drawn in: the player's own as they picked it, else the launcher's; the
/// theme's dim text for every tag while the colours are off (`own` is `None`).
pub fn shown_colour(tag: &str, own: Option<&Colours>, p: &Palette) -> Color32 {
    match own {
        None => p.weak,
        Some(own) => own.get(&tag.to_lowercase()).map_or_else(|| colour(tag, p), |&[r, g, b]| Color32::from_rgb(r, g, b)),
    }
}

/// Tags as one line of words. With colours on the word is still there: the colour only helps.
pub fn words<'a>(tags: impl Iterator<Item = &'a str>, font: FontId, own: Option<&Colours>, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (i, tag) in tags.enumerate() {
        if i > 0 {
            job.append(" · ", 0.0, TextFormat::simple(font.clone(), p.weak));
        }
        job.append(tag, 0.0, TextFormat::simple(font.clone(), shown_colour(tag, own, p)));
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_file_says_what_it_is() {
        for (path, kind) in [
            ("textures/a.dds", Some("texture")),
            ("Textures\\Interface\\icon.DDS", Some("ui")),
            ("meshes/a.nif", Some("model")),
            ("meshes/characters/head.egm", Some("model")),
            ("meshes/_male/locomotion/walk.kf", Some("animation")),
            ("meshes/animgroupoverride/set.json", Some("animation")),
            ("sound/fx/a.wav", Some("sound")),
            ("menus/main/hud.xml", Some("ui")),
            ("nvse/plugins/scripts/ln_mod.txt", Some("script")),
            ("nvse/user_defined_functions/mod/a.gek", Some("script")),
            ("video/a.bik", Some("video")),
            ("mod.esp", Some("plugin")),
            // Nothing the mod can be told by.
            ("readme.txt", None),
            ("nvse/plugins/mod.dll", None),
            ("textures/a.dds.hidden", None),
            ("fomod/moduleconfig.xml", None),
            ("noending", None),
        ] {
            assert_eq!(file_type(path), kind, "{path}");
        }
    }

    #[test]
    fn a_mod_is_named_by_what_it_holds_most_of() {
        let folder = std::env::temp_dir().join("nvf-types-none");
        assert_eq!(mod_types(&folder, &keys(&["a.esp", "meshes/a.nif", "textures/a.dds", "textures/b.dds"])), ["texture", "model"]);
        // A tie goes by the list's order; a plugin counts only when there is nothing else.
        assert_eq!(mod_types(&folder, &keys(&["textures/a.dds", "meshes/a.nif"])), ["model", "texture"]);
        assert_eq!(mod_types(&folder, &keys(&["patch.esp", "readme.txt"])), ["plugin"]);
        assert!(mod_types(&folder, &keys(&["readme.txt"])).is_empty());
        // An archive that is not there or cannot be read says nothing.
        assert_eq!(mod_types(&folder, &keys(&["a.esp", "a.bsa"])), ["plugin"]);
    }

    #[test]
    fn a_mod_says_what_its_plugin_is_about() {
        let folder = std::env::temp_dir().join(format!("nvf-types-about-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, bytes: Vec<u8>| std::fs::write(folder.join(name), bytes).unwrap();
        write("rain.esp", crate::plugin_facts::tests::plugin(&["FalloutNV.esm"], &[(b"WTHR", 1), (b"WTHR", 2), (b"CLMT", 3)]));
        write("fix.esp", crate::plugin_facts::tests::plugin(&["FalloutNV.esm", "Guns.esp"], &[(b"WEAP", 0x0100_0001)]));
        assert_eq!(mod_types(&folder, &keys(&["rain.esp", "textures/sky.dds"])), ["texture", "weather"]);
        assert_eq!(mod_types(&folder, &keys(&["fix.esp"])), ["patch"]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_same_tags_in_another_order_are_the_same() {
        assert!(same_tags(&keys(&["Model", "texture"]), &["texture", "model"]));
        assert!(!same_tags(&keys(&["model", "weather"]), &["texture", "model"]));
        assert!(!same_tags(&keys(&["model"]), &["texture", "model"]));
    }

    #[test]
    fn the_players_tags_are_the_saved_ones_and_those_in_use() {
        let mods: HashMap<String, Vec<String>> = [("a".to_string(), keys(&["texture", "Weather", "Keepers", "zz top"])), ("b".to_string(), keys(&["keepers"]))].into();
        assert_eq!(user_tags("\u{feff}Unused\n\nkeepers\nmodel\n", &mods), ["keepers", "Unused", "zz top"]);
        assert!(user_tags("", &HashMap::new()).is_empty());
    }

    #[test]
    fn a_tag_is_renamed_or_taken_out_where_it_is() {
        let mut tags = keys(&["model", "Old", "weather"]);
        assert!(retag(&mut tags, "old", Some("New")));
        assert_eq!(tags, ["model", "New", "weather"]);
        // Onto a tag that is there: kept once.
        assert!(retag(&mut tags, "New", Some("MODEL")));
        assert_eq!(tags, ["model", "weather"]);
        assert!(retag(&mut tags, "weather", None) && !retag(&mut tags, "weather", None));
        assert_eq!(tags, ["model"]);
    }

    #[test]
    fn a_tag_the_file_cannot_hold_is_refused() {
        assert_eq!(checked("  my tag "), Ok("my tag".to_string()));
        assert!(checked(" ").is_err() && checked("a,b").is_err() && checked("a\tb").is_err());
    }

    #[test]
    fn colours_are_off_until_wanted_and_the_players_own_win() {
        let p = &theme::THEMES[0].palette;
        let own = read_colours("Model\tff0080\nbad\nshort\tfff\n\t123456\n");
        assert_eq!(own.len(), 1);
        assert_eq!(shown_colour("model", None, p), p.weak);
        assert_eq!(shown_colour("MODEL", Some(&own), p), Color32::from_rgb(0xFF, 0, 0x80));
        assert_eq!(shown_colour("texture", Some(&own), p), colour("texture", p));
        assert_eq!(read_colours(&colours_text(&own)), own);
    }

    #[test]
    fn every_type_reads_in_every_theme() {
        for theme in theme::THEMES {
            for tag in TYPES.iter().chain(OFFERED) {
                let c = colour(tag, &theme.palette);
                for back in [theme.palette.card, theme.palette.selected] {
                    assert!(theme::contrast(c, back) >= crate::readable::TEXT, "{tag} in {}", theme.name);
                }
            }
        }
    }
}
