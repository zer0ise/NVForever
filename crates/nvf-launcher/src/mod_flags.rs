//! What of a mod will not work in NVForever, said on its row: a script extender plugin (DLL) is
//! never loaded, so a mod that is only a DLL does nothing unless the engine has its work built
//! in; and a script can call a function the engine only answers. A DLL is told by its name and
//! what else the mod holds: its code is never read. The functions come from the engine's own
//! reviewed list (build.rs), so they are those of the build the launcher came with.

use crate::mod_types::file_type;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// `name`, status, a line each: `y` works, `p` in part, `n` only answers, `r` under review.
const FUNCTIONS: &str = include_str!(concat!(env!("OUT_DIR"), "/extender_functions.tsv"));

/// DLLs whose work the engine does, by file name without `.dll`, and what players call them
/// (`fnv_script::vm::jip::PLUGINS`, and what the engine reads the files of itself).
const BUILT_IN: &[(&str, &str)] = &[
    ("jip_nvse", "JIP LN NVSE"),
    ("johnnyguitar", "JohnnyGuitar NVSE"),
    ("showoffnvse", "ShowOff xNVSE"),
    ("showoff_nvse", "ShowOff xNVSE"),
    ("knvse", "kNVSE"),
    ("lutana_nvse", "Lutana NVSE"),
    ("supnvse", "SUP NVSE"),
    ("sup_nvse", "SUP NVSE"),
    ("anhnvse", "AnhNVSE"),
    ("itr-nvse", "ITR NVSE"),
    ("nvse_stewie_tweaks", "lStewieAl's Tweaks"),
    ("stewie_tweaks", "lStewieAl's Tweaks"),
    ("improvedconsole", "Improved Console"),
    ("nvse_engine_optimizations", "Engine Optimizations"),
    ("highreslocalmaps", "High Resolution Local Maps"),
    ("nvtf", "NVTF"),
    ("nvac", "NVAC"),
    ("mcm", "The Mod Configuration Menu"),
    ("ui_organizer", "UIO"),
    ("uio", "UIO"),
    ("yui", "yUI"),
    ("baseobjectswapper", "Base Object Swapper"),
    ("betterflashlightnvse", "Better Flashlight"),
];

/// DLLs looked into and found to have nothing like them in the engine.
const NOT_THERE: &[&str] = &["ttwplayerhairprototype", "dynamicheadwearhairnv", "anacnative"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Word {
    Nothing,
    Partly,
    Unknown,
    BuiltIn,
    Working,
}

impl Word {
    pub fn text(self) -> &'static str {
        match self {
            Word::Nothing => "Does nothing",
            Word::Partly => "Partly",
            Word::Unknown => "Unknown",
            Word::BuiltIn => "Built in",
            Word::Working => "Working",
        }
    }
}

/// What a mod's row says, and why.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flag {
    pub word: Option<Word>,
    pub why: String,
    /// The mod is not needed at all: the engine does it, and nothing else is in it.
    pub spare: bool,
}

impl Flag {
    /// One word, always from the same few. The numbers are in `why`.
    pub fn label(&self) -> &'static str {
        self.word.map_or("", Word::text)
    }

    /// Something of the mod does not work, or may not.
    pub fn issue(&self) -> bool {
        matches!(self.word, Some(Word::Nothing | Word::Partly | Word::Unknown))
    }

    /// Worth a word right after the install: a mod that is all there is not.
    pub fn tell(&self) -> bool {
        self.issue() || self.spare
    }
}

/// A readme, a picture, an installer's own file: nothing the game reads.
pub fn not_for_the_game(key: &str) -> bool {
    let name = key.rsplit('/').next().unwrap_or(key);
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    if ext == "hidden" || key.starts_with("fomod/") || matches!(name, "desktop.ini" | "thumbs.db" | ".ds_store") {
        return true;
    }
    !key.contains('/') && matches!(ext, "" | "txt" | "md" | "pdf" | "doc" | "docx" | "rtf" | "odt" | "htm" | "html" | "url" | "log" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
}

/// The flag of a mod with the files `keys` (`mod_file_keys`), its scripts calling `calls`.
pub fn flag(keys: &[String], calls: &BTreeSet<&'static str>) -> Flag {
    let dlls: Vec<&str> = keys.iter().filter_map(|k| k.strip_prefix("nvse/plugins/")).filter(|k| !k.contains('/')).filter_map(|k| k.strip_suffix(".dll")).collect();
    let (mut have, mut lost, mut strange) = (Vec::new(), Vec::new(), Vec::new());
    for dll in &dlls {
        match BUILT_IN.iter().find(|(stem, _)| stem == dll) {
            Some((_, name)) => have.push(*name),
            None if NOT_THERE.contains(dll) => lost.push(format!("{dll}.dll")),
            None => strange.push(format!("{dll}.dll")),
        }
    }
    let status = functions();
    let with = |c: u8| calls.iter().copied().filter(|n| status.get(*n) == Some(&c)).collect::<Vec<_>>();
    let (none, part, unsure) = (with(b'n'), with(b'p'), with(b'r'));
    // Its own settings count: they are read by an engine that does the DLL's work.
    let rest = keys.iter().any(|k| !k.ends_with(".dll") && !not_for_the_game(k));
    let works_alone = keys.iter().any(|k| file_type(k).is_some()) || keys.iter().any(|k| k.ends_with(".bsa"));
    let word = if !lost.is_empty() && !works_alone && have.is_empty() {
        Some(Word::Nothing)
    } else if !lost.is_empty() {
        Some(Word::Partly)
    } else if !strange.is_empty() {
        Some(Word::Unknown)
    } else if !none.is_empty() {
        Some(Word::Partly)
    } else if !have.is_empty() && !rest {
        // Only for a mod you can do without: turning off one whose menus are used breaks them.
        Some(Word::BuiltIn)
    } else {
        // Nothing of it needs what the engine may lack: it works too. An empty mod says nothing.
        keys.iter().any(|k| !not_for_the_game(k)).then_some(Word::Working)
    };
    let mut why: Vec<String> = Vec::new();
    if !lost.is_empty() {
        let end = if works_alone { "The mod's other files still work." } else { "There is nothing else in the mod." };
        why.push(format!("NVForever does not load DLLs, and has nothing in place of {}. {end}", lost.join(", ")));
    }
    if !strange.is_empty() {
        why.push(format!("NVForever does not load DLLs, and the launcher does not know {}. What it did may be missing.", strange.join(", ")));
    }
    if !have.is_empty() {
        let end = if rest { "Keep the mod: the game still uses its other files." } else { "You can remove this mod." };
        why.push(format!("NVForever does the work of {} itself. {end}", have.join(", ")));
    }
    let list = |names: &[&str]| {
        let more = names.len().saturating_sub(12);
        let shown = names.iter().take(12).copied().collect::<Vec<_>>().join(", ");
        if more > 0 { format!("{shown} and {more} more") } else { shown }
    };
    // The headings of the Built-in Plugins table (src/builtin.rs), so a word means one thing.
    if !calls.is_empty() {
        why.push(format!("Script extender functions it uses: {}", calls.len()));
        why.push(format!("Working: {}", calls.len() - none.len() - part.len() - unsure.len()));
        for (what, names) in [("Partly", &part), ("Not yet", &none), ("Still being checked", &unsure)] {
            if !names.is_empty() {
                why.push(format!("{what}: {} ({})", names.len(), list(names)));
            }
        }
    }
    if why.is_empty() && word.is_some() {
        why.push("It needs no script extender functions or DLLs, so NVForever isn't missing anything for it.".into());
    }
    Flag { word, spare: word == Some(Word::BuiltIn), why: why.join("\n") }
}

fn functions() -> &'static HashMap<&'static str, u8> {
    static LIST: OnceLock<HashMap<&'static str, u8>> = OnceLock::new();
    LIST.get_or_init(|| FUNCTIONS.lines().filter_map(|l| l.split_once('\t')).filter_map(|(n, s)| Some((n, *s.as_bytes().first()?))).collect())
}

/// Adds the extender functions a script's source calls. What it declares as a variable, says in
/// quotes or in a comment is not a call.
fn calls_in(source: &str, out: &mut BTreeSet<&'static str>) {
    let known = functions();
    let source = source.to_ascii_lowercase();
    let mut own: HashSet<&str> = HashSet::new();
    let mut found: Vec<(&str, &'static str)> = Vec::new();
    for line in source.lines() {
        let mut declares = false;
        for (i, part) in line.split('"').enumerate() {
            if i % 2 == 1 {
                continue;
            }
            let (code, comment) = part.split_once(';').map_or((part, false), |(code, _)| (code, true));
            for word in code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()) {
                if declares {
                    own.insert(word);
                    declares = false;
                } else if matches!(word, "int" | "short" | "long" | "float" | "ref" | "reference" | "string_var" | "array_var") {
                    declares = true;
                } else if let Some((&name, _)) = known.get_key_value(word) {
                    found.push((word, name));
                }
            }
            if comment {
                break;
            }
        }
    }
    out.extend(found.into_iter().filter(|(word, _)| !own.contains(word)).map(|(_, name)| name));
}

/// The kinds of record that hold script source.
const WITH_SCRIPTS: &[&[u8]] = &[b"SCPT", b"QUST", b"INFO", b"TERM", b"PACK", b"PERK", b"IDLE"];

/// Hands `each` every script source in a plugin. One that is cut short gives what came before.
fn script_sources(data: &[u8], mut each: impl FnMut(&str)) {
    let u32_at = |d: &[u8], at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let mut at = 0;
    while let (Some(kind), Some(size)) = (data.get(at..at + 4), u32_at(data, at + 4)) {
        // Into a group: its records follow its header.
        let body = at + 24;
        if kind == b"GRUP" {
            at = body;
            continue;
        }
        let Some(record) = data.get(body..body.saturating_add(size)) else { return };
        at = body + size;
        if !WITH_SCRIPTS.contains(&kind) {
            continue;
        }
        let mut open = Vec::new();
        let packed = u32_at(data, body - 16).is_some_and(|flags| flags & 0x0004_0000 != 0);
        let record = if packed {
            use std::io::Read;
            let Some(inside) = record.get(4..) else { continue };
            // No script is near this long: a broken size must not take the memory.
            if flate2::read::ZlibDecoder::new(inside).take(32 << 20).read_to_end(&mut open).is_err() {
                continue;
            }
            &open[..]
        } else {
            record
        };
        let (mut sub, mut long) = (0, None);
        while let (Some(name), Some(size)) = (record.get(sub..sub + 4), record.get(sub + 4..sub + 6)) {
            let size = long.take().unwrap_or(usize::from(u16::from_le_bytes([size[0], size[1]])));
            let Some(body) = record.get(sub + 6..(sub + 6).saturating_add(size)) else { break };
            if name == b"XXXX" {
                long = u32_at(body, 0);
            } else if name == b"SCTX" {
                each(&String::from_utf8_lossy(body));
            }
            sub += 6 + size;
        }
    }
}

/// One line of a kNVSE file: whose animations are replaced, from which folder, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimSet {
    /// The plugin (lower case) and form number, or neither for everybody.
    pub target: (String, Option<u32>),
    pub folder: String,
    pub priority: i64,
    pub condition: String,
}

fn anim_sets(text: &str) -> Vec<AnimSet> {
    use serde_json::Value;
    let items = match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}').trim()) {
        Ok(Value::Array(a)) => a,
        Ok(v @ Value::Object(_)) => vec![v],
        _ => return Vec::new(),
    };
    let form = |v: &Value| match v {
        Value::String(s) => u32::from_str_radix(s.trim().trim_start_matches("0x").trim_start_matches("0X"), 16).ok(),
        Value::Number(n) => n.as_u64().map(|n| n as u32),
        _ => None,
    };
    let mut out = Vec::new();
    for item in items {
        let text = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or("").trim();
        let folder = text("folder").replace('\\', "/").trim_matches('/').to_ascii_lowercase();
        if folder.is_empty() {
            continue;
        }
        let forms: Vec<Option<u32>> = match item.get("form") {
            Some(Value::Array(a)) => a.iter().filter_map(form).map(Some).collect(),
            Some(v) => vec![form(v)],
            None => vec![None],
        };
        for form in forms {
            out.push(AnimSet { target: (text("mod").to_ascii_lowercase(), form.map(|f| f & 0x00FF_FFFF)), folder: folder.clone(), priority: item.get("priority").and_then(Value::as_i64).unwrap_or(0), condition: text("condition").to_string() });
        }
    }
    out
}

/// A mod's kNVSE files, by name in lower case.
pub type AnimFiles = HashMap<String, Arc<Vec<AnimSet>>>;

const ANIMS: &str = "meshes/animgroupoverride/";

/// Clips two mods replace for the same people or weapon from different folders, which no
/// comparison of file names shows.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimFight {
    pub winner: String,
    pub loser: String,
    pub clips: Vec<String>,
    pub why: String,
}

/// The fights among the mods that are on, `mods` in the list's order: name, files, and what each
/// kNVSE file of it says. As the engine picks: the higher priority, then the file whose name
/// comes later (`fnv_extender::nvse_anim_folders`).
pub fn anim_fights(mods: &[(&str, &[String], &AnimFiles)]) -> Vec<AnimFight> {
    // A clip two mods both have at one path is a shared file: the lower mod's is the one there.
    let mut owner: HashMap<&str, &str> = HashMap::new();
    let mut files: std::collections::BTreeMap<&str, (&str, &Arc<Vec<AnimSet>>)> = Default::default();
    for (name, keys, sets) in mods {
        let from = keys.partition_point(|k| k.as_str() < ANIMS);
        for key in keys[from..].iter().take_while(|k| k.starts_with(ANIMS)).filter(|k| k.ends_with(".kf")) {
            owner.insert(&key[ANIMS.len()..], name);
        }
        files.extend(sets.iter().map(|(file, sets)| (file.as_str(), (*name, sets))));
    }
    if files.len() < 2 {
        return Vec::new();
    }
    let mut clips: Vec<(&str, &str)> = owner.into_iter().collect();
    clips.sort_unstable();
    struct Has<'a> {
        rank: (i64, usize),
        condition: &'a str,
        path: &'a str,
        owner: &'a str,
    }
    // Each folder's clips once: a set for a hundred weapons names its folder a hundred times.
    let mut in_folder: HashMap<&str, Vec<(u32, &str, &str)>> = HashMap::new();
    let mut names: HashMap<String, u32> = HashMap::new();
    let mut targets: HashMap<&(String, Option<u32>), u32> = HashMap::new();
    let mut by_clip: HashMap<(u32, u32), Vec<Has>> = HashMap::new();
    for (order, set) in files.values().flat_map(|(_, sets)| sets.iter()).enumerate() {
        let found = in_folder.entry(&set.folder).or_insert_with(|| {
            let below = format!("{}/", set.folder);
            let from = clips.partition_point(|(path, _)| *path < below.as_str());
            let mine = clips[from..].iter().take_while(|(path, _)| path.starts_with(&below));
            mine.map(|&(path, owner)| {
                let next = names.len() as u32;
                (*names.entry(clip_name(&path[below.len()..])).or_insert(next), path, owner)
            })
            .collect()
        });
        let next = targets.len() as u32;
        let target = *targets.entry(&set.target).or_insert(next);
        for &(clip, path, owner) in found.iter() {
            by_clip.entry((target, clip)).or_default().push(Has { rank: (set.priority, order), condition: &set.condition, path, owner });
        }
    }
    #[derive(Default)]
    struct Found {
        clips: BTreeSet<u32>,
        higher: bool,
        while_holds: bool,
        both_hold: bool,
    }
    let mut found: HashMap<(&str, &str), Found> = HashMap::new();
    for ((_, clip), all) in &by_clip {
        for other in all {
            // The strongest of another mod's that beats it, from another folder.
            let Some(best) = all.iter().filter(|h| h.owner != other.owner && h.path != other.path && h.rank > other.rank).max_by_key(|h| h.rank) else { continue };
            let fight = found.entry((best.owner, other.owner)).or_default();
            fight.clips.insert(*clip);
            fight.higher |= best.rank.0 > other.rank.0;
            if !best.condition.is_empty() && best.condition != other.condition {
                fight.while_holds |= other.condition.is_empty();
                fight.both_hold |= !other.condition.is_empty();
            }
        }
    }
    let names: HashMap<u32, &str> = names.iter().map(|(name, id)| (*id, name.as_str())).collect();
    let mut out: Vec<AnimFight> = found
        .into_iter()
        .map(|((winner, loser), f)| {
            let how = if f.higher { "Its kNVSE file has the higher priority." } else { "Both have the same priority, and its kNVSE file comes later by name." };
            let when = match (f.while_holds, f.both_hold) {
                (_, true) => " Each has its own condition, so they only clash while both apply.",
                (true, _) => " It only plays while its condition applies. The other plays the rest of the time.",
                _ => "",
            };
            let mut clips: Vec<String> = f.clips.iter().map(|id| names[id].to_string()).collect();
            clips.sort();
            AnimFight { winner: winner.into(), loser: loser.into(), clips, why: format!("The same animations from different folders. {how}{when} The order in the mod list does not decide this.") }
        })
        .collect();
    out.sort_by(|a, b| b.clips.len().cmp(&a.clips.len()).then_with(|| (&a.winner, &a.loser).cmp(&(&b.winner, &b.loser))));
    out
}

/// What a clip is compared by: whose view, which weapon mods, and its name without the number of
/// a variant (`_r03`).
fn clip_name(path: &str) -> String {
    let (dirs, file) = path.rsplit_once('/').unwrap_or(("", path));
    let mut name = file.trim_end_matches(".kf");
    if let Some((stem, end)) = name.rsplit_once('_') {
        let number = end.strip_prefix('r').unwrap_or(end);
        if !stem.is_empty() && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
            name = stem;
        }
    }
    let mods: String = dirs.split('/').filter(|d| d.strip_prefix("mod").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).map(|d| format!("{d} ")).collect();
    let view = if dirs.contains("_1stperson") { "first person" } else { "third person" };
    format!("{mods}{name} ({view})")
}

/// What has to be read from a mod's files, beyond their names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub calls: BTreeSet<&'static str>,
    /// By the kNVSE file's name in lower case.
    pub anims: AnimFiles,
}

#[derive(Clone)]
enum Known {
    Calls(Arc<BTreeSet<&'static str>>),
    Anims(Arc<Vec<AnimSet>>),
}

/// One file's facts, kept by its size and time: only a file that changed is read again.
fn read(path: &Path, anims: bool) -> Option<Known> {
    type Kept = HashMap<PathBuf, ((u64, Option<SystemTime>), Known)>;
    static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
    let meta = std::fs::metadata(path).ok()?;
    let stamp = (meta.len(), meta.modified().ok());
    let kept = KEPT.get_or_init(Default::default);
    if let Some((was, known)) = kept.lock().ok().as_ref().and_then(|k| k.get(path)) {
        if *was == stamp {
            return Some(known.clone());
        }
    }
    let data = std::fs::read(path).ok()?;
    let known = if anims {
        Known::Anims(Arc::new(anim_sets(&String::from_utf8_lossy(&data))))
    } else {
        let mut calls = BTreeSet::new();
        if data.starts_with(b"TES4") {
            script_sources(&data, |text| calls_in(text, &mut calls));
        } else {
            calls_in(&String::from_utf8_lossy(&data), &mut calls);
        }
        Known::Calls(Arc::new(calls))
    };
    if let Ok(mut kept) = kept.lock() {
        kept.insert(path.to_path_buf(), (stamp, known.clone()));
    }
    Some(known)
}

/// The files of a mod that [`facts`] reads.
pub fn to_read(keys: &[String]) -> Vec<String> {
    let script = |k: &str| (k.starts_with("nvse/plugins/scripts/") || k.starts_with("nvse/user_defined_functions/")) && (k.ends_with(".txt") || k.ends_with(".gek"));
    let anims = |k: &str| k.strip_prefix(ANIMS).is_some_and(|k| k.ends_with(".json") && !k.contains('/'));
    keys.iter().filter(|k| k.ends_with(".esp") || k.ends_with(".esm") || script(k) || anims(k)).cloned().collect()
}

/// Reads the files `keys` below `root`.
pub fn facts(root: &Path, keys: &[String]) -> Facts {
    let mut out = Facts::default();
    for key in keys {
        match read(&root.join(key), key.ends_with(".json")) {
            Some(Known::Calls(calls)) => out.calls.extend(calls.iter()),
            Some(Known::Anims(sets)) => {
                out.anims.insert(key[ANIMS.len()..].to_string(), sets);
            }
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(list: &[&str]) -> Vec<String> {
        list.iter().map(|k| k.to_string()).collect()
    }

    fn word(list: &[&str]) -> Option<Word> {
        flag(&keys(list), &BTreeSet::new()).word
    }

    fn one_with(status: u8) -> &'static str {
        functions().iter().filter(|(_, s)| **s == status).map(|(n, _)| *n).min().unwrap()
    }

    #[test]
    fn a_dll_is_told_by_its_name_and_what_is_beside_it() {
        assert_eq!(word(&["nvse/plugins/ttwplayerhairprototype.dll", "readme.txt"]), Some(Word::Nothing));
        assert_eq!(word(&["nvse/plugins/anacnative.dll", "a.esp"]), Some(Word::Partly));
        assert_eq!(word(&["nvse/plugins/somebody_new.dll"]), Some(Word::Unknown), "never called broken");
        let plain = flag(&keys(&["textures/a.dds", "a.esp"]), &BTreeSet::new());
        assert!(plain.word == Some(Word::Working) && !plain.tell() && plain.why.contains("needs no script extender"), "{plain:?}");
        assert_eq!((word(&[]), word(&["readme.txt", "fomod/info.xml"])), (None, None), "nothing in it to work");
        let spare = flag(&keys(&["nvse/plugins/jip_nvse.dll"]), &BTreeSet::new());
        assert!(spare.word == Some(Word::BuiltIn) && spare.spare && spare.tell(), "{spare:?}");
        let kept = flag(&keys(&["nvse/plugins/mcm.dll", "menus/mcm.xml"]), &BTreeSet::new());
        assert!(kept.word == Some(Word::Working) && !kept.spare && !kept.tell() && kept.why.contains("Keep the mod"), "{kept:?}");
        // Its settings alone are a reason to keep it.
        assert!(!flag(&keys(&["nvse/plugins/yui.dll", "nvse/plugins/yui.ini"]), &BTreeSet::new()).spare);
    }

    #[test]
    fn calls_are_counted_and_only_those_that_do_nothing_flag_the_mod() {
        let (yes, part, none) = (one_with(b'y'), one_with(b'p'), one_with(b'n'));
        let fine = flag(&keys(&["a.esp"]), &BTreeSet::from([yes, part]));
        assert_eq!((fine.word, fine.label(), fine.issue()), (Some(Word::Working), "Working", false));
        assert!(fine.why.contains(part), "{}", fine.why);
        let short = flag(&keys(&["a.esp"]), &BTreeSet::from([yes, part, none]));
        assert_eq!((short.word, short.label(), short.issue()), (Some(Word::Partly), "Partly", true));
        assert!(short.why.contains("Working: 1") && short.why.contains("Partly: 1") && short.why.contains("Not yet: 1"), "{}", short.why);
        assert!(short.why.contains(none), "{}", short.why);
    }

    #[test]
    fn a_name_in_quotes_a_comment_or_a_variable_is_no_call() {
        let (a, b) = (one_with(b'y'), one_with(b'n'));
        let said = |text: String| {
            let mut out = BTreeSet::new();
            calls_in(&text, &mut out);
            out
        };
        assert_eq!(said(format!("if player.{} == 1 ; {b}\n say \"{b}\"", a.to_uppercase())), BTreeSet::from([a]));
        assert!(said(format!("float {b}\nset {b} to 1")).is_empty());
        assert_eq!(said(format!("say \"x ; y\" {a}")), BTreeSet::from([a]), "a ; in quotes is no comment");
    }

    #[test]
    fn scripts_are_found_in_a_plugin_packed_or_not() {
        use std::io::Write;
        let sub = |name: &[u8; 4], body: &[u8]| [&name[..], &(body.len() as u16).to_le_bytes(), body].concat();
        let record = |kind: &[u8; 4], flags: u32, body: &[u8]| [&kind[..], &(body.len() as u32).to_le_bytes(), &flags.to_le_bytes(), &[0u8; 12], body].concat();
        let plain = [sub(b"EDID", b"x\0"), sub(b"SCTX", b"one")].concat();
        let long = [sub(b"XXXX", &3u32.to_le_bytes()), [&b"SCTX\0\0"[..], b"two"].concat(), sub(b"SCTX", b"three")].concat();
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&sub(b"SCTX", b"four")).unwrap();
        let packed = [&9u32.to_le_bytes()[..], &z.finish().unwrap()].concat();
        let inside = [record(b"SCPT", 0, &plain), record(b"ARMO", 0, &sub(b"SCTX", b"no")), record(b"QUST", 0, &long), record(b"INFO", 0x0004_0000, &packed)].concat();
        let mut data = record(b"TES4", 0, b"");
        data.extend(record(b"GRUP", 0, b""));
        data.extend(inside);
        let mut got = Vec::new();
        script_sources(&data, |t| got.push(t.to_string()));
        assert_eq!(got, ["one", "two", "three", "four"]);
        // Cut anywhere, it ends without a fuss.
        for end in 0..data.len() {
            script_sources(&data[..end], |_| {});
        }
    }

    #[test]
    fn clips_from_two_folders_for_the_same_people_are_a_fight() {
        let (a, b) = ("meshes/animgroupoverride/one/mtforward_r01.kf", "meshes/animgroupoverride/two/mtforward.kf");
        let set = |text: &str| Arc::new(anim_sets(text));
        let of = |file: &str, text: &str| HashMap::from([(file.to_string(), set(text))]);
        let (ka, kb) = (keys(&[a, "meshes/animgroupoverride/one/_1stperson/idle.kf"]), keys(&[b, "meshes/animgroupoverride/two/idle.kf"]));
        let run = |ja: &str, jb: &str| anim_fights(&[("A", &ka, &of("a.json", ja)), ("B", &kb, &of("b.json", jb))]);
        // Same priority: the file later by name.
        let got = run(r#"[{"folder":"one"}]"#, r#"[{"folder":"Two\\"}]"#);
        assert_eq!((got.len(), got[0].winner.as_str(), got[0].clips.as_slice()), (1, "B", &["mtforward (third person)".to_string()][..]));
        // A higher priority beats that, whatever the order.
        assert_eq!(run(r#"{"folder":"one","priority":3}"#, r#"[{"folder":"two"}]"#)[0].winner, "A");
        // Another weapon: no fight. Conditions: still one, and it says when.
        assert!(run(r#"[{"folder":"one","mod":"X.esp","form":"0x12"}]"#, r#"[{"folder":"two"}]"#).is_empty());
        assert!(run(r#"[{"folder":"one","condition":"a"}]"#, r#"[{"folder":"two","condition":"b"}]"#)[0].why.contains("both apply"));
        assert!(run(r#"[{"folder":"one"}]"#, r#"[{"folder":"two","condition":"b"}]"#)[0].why.contains("only plays while"));
        // Broken files say nothing.
        assert!(run("[{", r#"[{"folder":"two"}]"#).is_empty());
    }

    #[test]
    fn papers_and_hidden_files_are_not_for_the_game() {
        for no in ["readme.txt", "license", "fomod/info.xml", "textures/a.dds.hidden", "textures/desktop.ini", "shot.png"] {
            assert!(not_for_the_game(no), "{no}");
        }
        for yes in ["textures/a.dds", "nvse/plugins/scripts/gr_a.txt", "a.esp", "nvse/plugins/yui.ini", "menus/a.xml"] {
            assert!(!not_for_the_game(yes), "{yes}");
        }
    }
}
