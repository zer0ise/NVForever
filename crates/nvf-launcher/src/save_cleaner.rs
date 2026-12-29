//! The Save Cleaner: what a save holds that nothing can use any more, and a copy of it without.
//!
//! What it takes out:
//! - Script copies: the code a script handed to the extender (its lambdas). The game keeps each
//!   one in every save, and a mod made of loose scripts makes a new set at each start, so a save
//!   grows with every load. One that nothing in the save names can never be called again.
//! - Old references: entries for things a mod that is still on no longer has, after an update or
//!   another version of it. The game itself drops what belongs to a mod that is gone
//!   (docs/design/save-load.md §4.1), so those are only named.
//! - A mod's scripts, only when the player picks them: their variables, so they start afresh.
//!
//! Everything else is copied as it is written, number for number: only the fields named here are
//! read into their parts. The save itself is never changed.

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// Where the lambdas' numbers start, and end (`fnv_game::game::LAMBDA_BASE`, `FIRST_DYNAMIC`).
const LAMBDAS: std::ops::Range<u32> = 0xFE80_0000..0xFF00_0000;
/// The game's own files: nothing of theirs is ever an old reference, and their scripts stay.
const OFFICIAL: &[&str] = &["falloutnv.esm", "deadmoney.esm", "honesthearts.esm", "oldworldblues.esm", "lonesomeroad.esm", "gunrunnersarsenal.esm", "classicpack.esm", "mercenarypack.esm", "tribalpack.esm", "caravanpack.esm"];
/// The parts of the save whose entries stand under a form's number, and nothing else hangs on.
const TABLES: &[&str] = &["quests", "extra", "actor_picks", "object_groups"];

/// An object's entries in the order they are written, each value as its own text.
#[derive(Default)]
struct Entries(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Entries;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Entries, A::Error> {
                let mut out = Vec::new();
                while let Some(e) = m.next_entry()? {
                    out.push(e);
                }
                Ok(Entries(out))
            }
        }
        d.deserialize_map(V)
    }
}

impl Serialize for Entries {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.0.iter().map(|(k, v)| (k, v)))
    }
}

impl Entries {
    fn read(raw: &RawValue) -> Result<Self, String> {
        serde_json::from_str(raw.get()).map_err(|e| format!("This save's layout isn't one the cleaner knows, so it was left alone ({e})."))
    }
    fn raw(&self) -> Result<Box<RawValue>, String> {
        serde_json::value::to_raw_value(self).map_err(|e| e.to_string())
    }
    fn get(&self, key: &str) -> Option<&RawValue> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| &**v)
    }
    fn set(&mut self, key: &str, value: Box<RawValue>) {
        if let Some((_, v)) = self.0.iter_mut().find(|(k, _)| k == key) {
            *v = value;
        }
    }
}

fn list(raw: Option<&RawValue>) -> Result<Vec<Box<RawValue>>, String> {
    raw.map_or(Ok(Vec::new()), |r| serde_json::from_str(r.get()).map_err(|e| format!("This save's layout isn't one the cleaner knows, so it was left alone ({e}).")))
}

/// `0x01234567` as its number.
fn form(text: &str) -> Option<u32> {
    let hex = text.strip_prefix("0x").filter(|h| h.len() == 8)?;
    u32::from_str_radix(hex, 16).ok()
}

/// The lambda numbers `text` could name: every run of figures and every `0x` number in range,
/// whatever it stands for. Too many are kept rather than one too few.
fn named(text: &str, into: &mut HashSet<u32>) {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        if b[i] == b'0' && b.get(i + 1).is_some_and(|c| matches!(c, b'x' | b'X')) {
            i += 2;
            while i < b.len() && b[i].is_ascii_hexdigit() {
                i += 1;
            }
            into.extend(u32::from_str_radix(&text[from + 2..i], 16).ok().filter(|n| LAMBDAS.contains(n)));
        } else {
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            into.extend(text[from..i].parse::<u32>().ok().filter(|n| LAMBDAS.contains(n)));
        }
    }
}

// ---- What the plugins hold ----

/// Every form the mods' plugins hold now, numbered as in one save.
#[derive(Default)]
struct Records {
    forms: HashSet<u32>,
    /// The save's plugins that were read whole: only theirs can be told to be gone.
    read: HashSet<u8>,
}

/// A plugin's masters, and the number and place of each of its records, by its own numbering.
fn plugin_forms(b: &[u8]) -> Option<(Vec<String>, Vec<u32>)> {
    let word = |at: usize| b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    if b.get(..4)? != b"TES4" {
        return None;
    }
    let head = word(4)? as usize;
    let mut masters = Vec::new();
    let mut at = 24;
    while at + 6 <= 24 + head {
        let size = usize::from(u16::from_le_bytes([*b.get(at + 4)?, *b.get(at + 5)?]));
        if b.get(at..at + 4)? == b"MAST" {
            masters.push(String::from_utf8_lossy(b.get(at + 6..at + 6 + size)?).trim_end_matches('\0').to_ascii_lowercase());
        }
        at += 6 + size;
    }
    let mut forms = Vec::new();
    at = 24 + head;
    while at < b.len() {
        // A group's head is as long as a record's, and its records follow it.
        if b.get(at..at + 4)? == b"GRUP" {
            at += 24;
            continue;
        }
        let size = word(at + 4)? as usize;
        forms.push(word(at + 12)?);
        at = at.checked_add(24 + size).filter(|&next| next <= b.len())?;
    }
    Some((masters, forms))
}

impl Records {
    /// `now`: the plugins that are on, with their files. `saved`: the save's own list.
    fn read(saved: &[String], now: &[(String, Option<PathBuf>)]) -> Self {
        let place = |name: &str| saved.iter().position(|s| s == name).and_then(|i| u8::try_from(i).ok());
        let mut out = Records::default();
        let mut whole = true;
        for (name, file) in now {
            let name = name.to_ascii_lowercase();
            if OFFICIAL.contains(&name.as_str()) {
                continue;
            }
            let Some((masters, forms)) = file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| plugin_forms(&b)) else {
                // It may hold forms of another plugin's: then none can be told to be gone.
                whole = false;
                continue;
            };
            let own = place(&name);
            let of: Vec<Option<u8>> = masters.iter().map(|m| place(m)).collect();
            out.forms.extend(forms.into_iter().filter_map(|f| {
                let plugin = of.get((f >> 24) as usize).copied().unwrap_or(own)?;
                Some(u32::from(plugin) << 24 | (f & 0x00FF_FFFF))
            }));
            out.read.extend(own);
        }
        if !whole {
            out.read.clear();
        }
        out
    }

    /// Whether `id` is a form of a mod that is on, which that mod no longer has.
    fn old(&self, id: u32) -> bool {
        self.read.contains(&((id >> 24) as u8)) && !self.forms.contains(&id)
    }
}

// ---- Looking ----

/// What was found in a save.
#[derive(Default)]
pub(crate) struct Found {
    pub size: u64,
    /// Script copies nothing names, their bytes, and how many there are in all.
    pub copies: usize,
    pub copies_size: u64,
    pub all_copies: usize,
    /// Old references, by mod.
    pub old: BTreeMap<String, usize>,
    /// Plugins the save was made with that are off or gone: the game drops what is theirs.
    pub gone: Vec<String>,
    /// How many scripts of each mod have something kept.
    pub scripts: BTreeMap<String, usize>,
    records: Records,
}

impl Found {
    pub fn old_count(&self) -> usize {
        self.old.values().sum()
    }
}

/// What to take out.
#[derive(Clone, Default)]
pub(crate) struct Want {
    pub copies: bool,
    pub old: bool,
    /// Mods whose scripts go, by plugin.
    pub scripts: BTreeSet<String>,
}

struct Open {
    file: fnv_save::SaveFile,
    body: Entries,
    game: Entries,
    /// The save's plugins, in lower case.
    plugins: Vec<String>,
}

impl Open {
    fn read(path: &Path) -> Result<Self, String> {
        let file = fnv_save::read(path).map_err(|e| e.to_string())?;
        let body: Entries = serde_json::from_slice(&file.body).map_err(|e| format!("This save could not be read: {e}"))?;
        if body.get("format").map(RawValue::get) != Some(&format!("\"{}\"", fnv_save::BODY_FORMAT)) {
            return Err("This save's layout is newer than the cleaner knows, so it was left alone.".into());
        }
        let game = Entries::read(body.get("game").ok_or("This save has no game in it.")?)?;
        let plugins = file.header.plugins.iter().map(|p| p.name.to_ascii_lowercase()).collect();
        Ok(Self { file, body, game, plugins })
    }

    /// The name of the plugin a form is from, as the save spells it.
    fn plugin(&self, id: u32) -> Option<&str> {
        self.file.header.plugins.get((id >> 24) as usize).map(|p| p.name.as_str())
    }

    /// The lambdas, each with whether anything can still call it.
    fn lambdas(&self) -> Result<Vec<(Box<RawValue>, bool)>, String> {
        #[derive(Deserialize)]
        struct Handle {
            #[serde(default)]
            handle: Option<u32>,
        }
        let all = list(self.game.get("lambdas"))?;
        let mut handles = Vec::with_capacity(all.len());
        for l in &all {
            // An older save's go by their place in the list, so none can be taken out.
            let Some(handle) = serde_json::from_str::<Handle>(l.get()).ok().and_then(|h| h.handle) else {
                return Ok(all.into_iter().map(|l| (l, true)).collect());
            };
            handles.push(handle);
        }
        let mut used = HashSet::new();
        for (_, v) in self.body.0.iter().filter(|(k, _)| k != "game").chain(self.game.0.iter().filter(|(k, _)| k != "lambdas")) {
            named(v.get(), &mut used);
        }
        // One that is kept can name others.
        let mut keep = vec![false; all.len()];
        loop {
            let more: Vec<usize> = (0..all.len()).filter(|&i| !keep[i] && used.contains(&handles[i])).collect();
            if more.is_empty() {
                break;
            }
            for i in more {
                keep[i] = true;
                named(all[i].get(), &mut used);
            }
        }
        Ok(all.into_iter().zip(keep).collect())
    }
}

/// A script's kept variables: whose they are, and the script.
#[derive(Deserialize)]
struct Key {
    #[serde(default)]
    reference: Option<String>,
    #[serde(default)]
    quest: Option<String>,
    #[serde(default)]
    challenge: Option<String>,
}

#[derive(Deserialize)]
struct Script {
    #[serde(default)]
    script: Option<String>,
}

/// An instance's forms: what it stands on, and its script.
fn instance(raw: &RawValue) -> (Vec<u32>, Option<u32>) {
    let Ok((key, script)) = serde_json::from_str::<(Key, Script)>(raw.get()) else { return (Vec::new(), None) };
    ([key.reference, key.quest, key.challenge].into_iter().flatten().filter_map(|t| form(&t)).collect(), script.script.and_then(|t| form(&t)))
}

/// Reads a save and works out what could go. `now`: the plugins that are on, in order.
pub(crate) fn look(path: &Path, now: &[(String, Option<PathBuf>)]) -> Result<Found, String> {
    let open = Open::read(path)?;
    let mut found = Found { size: path.metadata().map_or(0, |m| m.len()), records: Records::read(&open.plugins, now), ..Found::default() };
    found.gone = open.file.header.plugins.iter().filter(|p| !now.iter().any(|(n, _)| n.eq_ignore_ascii_case(&p.name))).map(|p| p.name.clone()).collect();
    for (l, used) in open.lambdas()? {
        found.all_copies += 1;
        if !used {
            found.copies += 1;
            found.copies_size += l.get().len() as u64 + 1;
        }
    }
    let mut old: BTreeMap<String, usize> = BTreeMap::new();
    let mut note = |id: u32| *old.entry(open.plugin(id).unwrap_or("?").to_string()).or_default() += 1;
    for table in TABLES {
        if let Some(raw) = open.game.get(table) {
            Entries::read(raw)?.0.iter().filter_map(|(k, _)| form(k)).filter(|&id| found.records.old(id)).for_each(&mut note);
        }
    }
    for i in list(open.game.get("instances"))? {
        let (on, script) = instance(&i);
        if let Some(id) = on.iter().copied().chain(script).find(|&id| found.records.old(id)) {
            note(id);
        }
        if let Some(name) = script.and_then(|s| open.plugin(s)).filter(|n| !OFFICIAL.contains(&n.to_ascii_lowercase().as_str()) && !found.gone.iter().any(|g| g == n)) {
            *found.scripts.entry(name.to_string()).or_default() += 1;
        }
    }
    found.old = old;
    Ok(found)
}

// ---- Cleaning ----

/// What a clean did.
#[derive(Debug, PartialEq)]
pub(crate) struct Cleaned {
    pub name: String,
    pub before: u64,
    pub after: u64,
}

/// Writes the save's cleaned copy beside it, under a name of its own.
pub(crate) fn clean(path: &Path, found: &Found, want: &Want) -> Result<Cleaned, String> {
    let mut open = Open::read(path)?;
    if want.copies {
        let kept: Vec<Box<RawValue>> = open.lambdas()?.into_iter().filter(|(_, used)| *used).map(|(l, _)| l).collect();
        if kept.is_empty() {
            // The save says which parts it holds: one that is empty would be missed at the load.
            open.game.0.retain(|(k, _)| k != "lambdas");
            if let Some(held) = open.game.get("extender_saved").and_then(|r| serde_json::from_str::<Vec<String>>(r.get()).ok()) {
                let held: Vec<String> = held.into_iter().filter(|h| h != "lambdas").collect();
                open.game.set("extender_saved", serde_json::value::to_raw_value(&held).map_err(|e| e.to_string())?);
            }
        } else {
            open.game.set("lambdas", serde_json::value::to_raw_value(&kept).map_err(|e| e.to_string())?);
        }
    }
    if want.old {
        for table in TABLES {
            if let Some(raw) = open.game.get(table) {
                let mut entries = Entries::read(raw)?;
                entries.0.retain(|(k, _)| !form(k).is_some_and(|id| found.records.old(id)));
                let raw = entries.raw()?;
                open.game.set(table, raw);
            }
        }
    }
    if want.old || !want.scripts.is_empty() {
        let mut all = list(open.game.get("instances"))?;
        all.retain(|i| {
            let (on, script) = instance(i);
            let old = want.old && on.iter().copied().chain(script).any(|id| found.records.old(id));
            let picked = script.and_then(|s| open.plugin(s)).is_some_and(|n| want.scripts.contains(n));
            !old && !picked
        });
        open.game.set("instances", serde_json::value::to_raw_value(&all).map_err(|e| e.to_string())?);
    }
    let game = open.game.raw()?;
    open.body.set("game", game);
    let body = serde_json::to_vec(&open.body).map_err(|e| e.to_string())?;

    let dir = path.parent().ok_or("The save has no folder.")?;
    let (to, name) = free_name(dir, path)?;
    let mut header = open.file.header;
    // Its own save, just above the one it came from in the list.
    header.kind = fnv_save::SaveKind::Manual;
    header.saved_unix += 1;
    fnv_save::write(&to, &header, &open.file.shot, &body, false).map_err(|e| e.to_string())?;
    // Read back before it is called done.
    let back = Open::read(&to).and_then(|o| if o.file.body == body { Ok(()) } else { Err("The copy came out different.".into()) });
    if let Err(e) = back {
        let _ = std::fs::remove_file(&to);
        return Err(format!("The cleaned copy was not right, so it was removed. Your save is as it was. {e}"));
    }
    Ok(Cleaned { name, before: found.size, after: to.metadata().map_or(0, |m| m.len()) })
}

/// The first free "<save> cleaned" in `dir`.
fn free_name(dir: &Path, path: &Path) -> Result<(PathBuf, String), String> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Save");
    let stem = stem.strip_suffix(" cleaned").unwrap_or(stem);
    for n in 1..1000 {
        let name = if n == 1 { format!("{stem} cleaned") } else { format!("{stem} cleaned {n}") };
        // A name the game would not take, for its length or its letters: a plain one.
        let (to, name) = match fnv_save::path_of(dir, &name) {
            Ok(to) => (to, name),
            Err(_) => {
                let name = format!("Cleaned save {n}");
                (fnv_save::path_of(dir, &name).map_err(|e| e.to_string())?, name)
            }
        };
        if !to.exists() {
            return Ok((to, name));
        }
    }
    Err("There are too many cleaned copies of this save. Delete some first.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: &[u8; 4], id: u32, data: &[u8]) -> Vec<u8> {
        let mut b = kind.to_vec();
        b.extend((data.len() as u32).to_le_bytes());
        b.extend([0; 4]);
        b.extend(id.to_le_bytes());
        b.extend([0; 8]);
        b.extend(data);
        b
    }

    fn plugin(masters: &[&str], forms: &[u32]) -> Vec<u8> {
        let mut head = Vec::new();
        for m in masters {
            head.extend(b"MAST");
            head.extend((m.len() as u16 + 1).to_le_bytes());
            head.extend(m.as_bytes());
            head.push(0);
        }
        let mut b = record(b"TES4", 0, &head);
        b.extend(b"GRUP");
        b.extend([0; 20]);
        for &f in forms {
            b.extend(record(b"QUST", f, b"some data"));
        }
        b
    }

    struct Bench(PathBuf);
    impl Bench {
        fn new(tag: &str) -> Self {
            let d = std::env::temp_dir().join(format!("nvf-cleaner-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Self(d)
        }
        fn save(&self, body: &str) -> PathBuf {
            let mut h = fnv_save::SaveHeader::new(fnv_save::SaveKind::Quick);
            h.saved_unix = 100;
            h.plugins = ["FalloutNV.esm", "Mod.esm", "Gone.esp"].map(|n| fnv_save::PluginEntry { name: n.into(), size: 1 }).to_vec();
            let p = self.0.join("quicksave.nvfsave");
            fnv_save::write(&p, &h, b"shot", body.as_bytes(), false).unwrap();
            p
        }
        /// Mod.esm has form 0x10 only; the plugin at 02 is off.
        fn now(&self) -> Vec<(String, Option<PathBuf>)> {
            let p = self.0.join("Mod.esm");
            std::fs::write(&p, plugin(&["FalloutNV.esm"], &[0x0100_0010, 0x0000_0014])).unwrap();
            vec![("falloutnv.esm".into(), None), ("Mod.esm".into(), Some(p))]
        }
    }
    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const BODY: &str = r#"{"format":"nvf.save.body/1","game":{"format":"fnv.game.state/2-lambda-handles","rng":340282366920938463463374607431768211455,"odd":0.10000000000000000555,
        "lambdas":[{"handle":4269801472,"unit":"ScriptRunner\\a.txt","lambda":{"calls":4269801475}},{"handle":4269801473,"unit":"ScriptRunner\\a.txt","lambda":{}},{"handle":4269801474,"unit":"ScriptRunner\\a.txt","lambda":{}},{"handle":4269801475,"unit":"x","lambda":{}}],
        "extender_saved":["ext","lambdas"],
        "quests":{"0x00000014":{},"0x01000010":{"running":true},"0x01000011":{},"0x02000001":{}},
        "extra":{"0x01000099":{},"0xFF000001":{}},
        "instances":[[{"kind":"quest","quest":"0x01000010"},{"script":"0x01000010","vars":{"1":{"ref":4269801472}}}],[{"kind":"ref","reference":"0x00000099"},{"script":"0x01000012","vars":{}}],[{"kind":"ref","reference":"0x00000098"},{"script":"0x00000097","vars":{}}]]},
        "engine":{"format":"nvf.engine.state/1"},"codemods":{}}"#;

    #[test]
    fn a_look_finds_what_nothing_uses() {
        let b = Bench::new("look");
        let found = look(&b.save(BODY), &b.now()).unwrap();
        assert_eq!((found.copies, found.all_copies), (2, 4), "one is in a variable, and that one names another");
        assert_eq!(found.old.get("Mod.esm"), Some(&3), "a quest, a reference and a script it no longer has");
        assert_eq!(found.old_count(), 3, "the base game's and a made reference are not judged, nor a mod that is off");
        assert_eq!(found.gone, ["Gone.esp"]);
        assert_eq!(found.scripts, BTreeMap::from([("Mod.esm".to_string(), 2)]));
    }

    #[test]
    fn a_clean_makes_a_copy_and_leaves_the_rest_to_the_letter() {
        let b = Bench::new("clean");
        let save = b.save(BODY);
        let was = std::fs::read(&save).unwrap();
        let found = look(&save, &b.now()).unwrap();
        let done = clean(&save, &found, &Want { copies: true, old: true, scripts: BTreeSet::new() }).unwrap();
        assert_eq!(done.name, "quicksave cleaned");
        assert!(done.after < done.before);
        assert_eq!(std::fs::read(&save).unwrap(), was, "the save itself is not touched");
        let new = fnv_save::read(&b.0.join("quicksave cleaned.nvfsave")).unwrap();
        assert_eq!((new.header.kind, new.header.saved_unix, new.shot.as_slice()), (fnv_save::SaveKind::Manual, 101, &b"shot"[..]));
        let text = String::from_utf8(new.body).unwrap();
        for kept in ["340282366920938463463374607431768211455", "0.10000000000000000555", "4269801472,", "\"handle\":4269801475", "0x01000010", "0x02000001", "0xFF000001", "0x00000098"] {
            assert!(text.contains(kept), "{kept}");
        }
        for gone in ["4269801473", "4269801474", "0x01000011", "0x01000099", "0x01000012"] {
            assert!(!text.contains(gone), "{gone}");
        }
        // Clean already: nothing more is found, and the next copy has a name of its own.
        let again = look(&b.0.join("quicksave cleaned.nvfsave"), &b.now()).unwrap();
        assert_eq!((again.copies, again.old_count()), (0, 0));
        assert_eq!(clean(&save, &found, &Want { copies: true, ..Want::default() }).unwrap().name, "quicksave cleaned 2");
    }

    #[test]
    fn scripts_go_only_when_picked() {
        let b = Bench::new("scripts");
        let save = b.save(BODY);
        let found = look(&save, &b.now()).unwrap();
        clean(&save, &found, &Want { scripts: BTreeSet::from(["Mod.esm".to_string()]), ..Want::default() }).unwrap();
        let text = String::from_utf8(fnv_save::read(&b.0.join("quicksave cleaned.nvfsave")).unwrap().body).unwrap();
        assert!(!text.contains("\"script\":\"0x01000010\"") && !text.contains("0x01000012") && text.contains("0x00000097"));
        assert!(text.contains("\"0x01000010\":{\"running\":true}") && text.contains("4269801473"), "its quest and the copies stay");
    }

    #[test]
    fn the_last_copy_takes_its_part_along() {
        let b = Bench::new("last");
        let save = b.save(r#"{"format":"nvf.save.body/1","game":{"lambdas":[{"handle":4269801472,"unit":"a"}],"extender_saved":["ext","lambdas"]},"engine":{}}"#);
        let found = look(&save, &b.now()).unwrap();
        clean(&save, &found, &Want { copies: true, ..Want::default() }).unwrap();
        let text = String::from_utf8(fnv_save::read(&b.0.join("quicksave cleaned.nvfsave")).unwrap().body).unwrap();
        assert_eq!(text, r#"{"format":"nvf.save.body/1","game":{"extender_saved":["ext"]},"engine":{}}"#);
    }

    #[test]
    fn what_is_not_understood_is_left_alone() {
        let b = Bench::new("odd");
        // Copies that go by their place in the list, from an older version.
        let found = look(&b.save(r#"{"format":"nvf.save.body/1","game":{"lambdas":[{"unit":"a"},{"unit":"b"}]},"engine":{}}"#), &b.now()).unwrap();
        assert_eq!((found.copies, found.all_copies), (0, 2));
        assert!(look(&b.save(r#"{"format":"nvf.save.body/9","game":{}}"#), &b.now()).is_err());
        // A plugin that can't be read may hold the forms that seem to be missing.
        let mut now = b.now();
        now.push(("Broken.esp".into(), Some(b.0.join("nothing.esp"))));
        assert_eq!(look(&b.save(BODY), &now).unwrap().old_count(), 0);
        assert!(plugin_forms(&plugin(&["A.esm"], &[1])[..70]).is_none());
        assert_eq!(plugin_forms(&plugin(&["A.esm"], &[1, 0x0100_0002])), Some((vec!["a.esm".into()], vec![1, 0x0100_0002])));
    }

    /// `CLEAN_SAVE` is cleaned beside itself with the plugins `CLEAN_PLUGINS` lists as paths.
    #[test]
    #[ignore]
    fn a_real_save_is_cleaned() {
        let path = PathBuf::from(std::env::var("CLEAN_SAVE").unwrap());
        let now: Vec<(String, Option<PathBuf>)> = std::fs::read_to_string(std::env::var("CLEAN_PLUGINS").unwrap()).unwrap().lines().filter(|l| !l.is_empty()).map(PathBuf::from).map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), Some(p))).collect();
        let at = std::time::Instant::now();
        let f = look(&path, &now).unwrap();
        println!("looked in {:.2} s: {} of {} copies, {} bytes of {}; old {:?}; gone {:?}; scripts {:?}", at.elapsed().as_secs_f64(), f.copies, f.all_copies, f.copies_size, f.size, f.old, f.gone, f.scripts);
        let at = std::time::Instant::now();
        println!("{:?} in {:.2} s", clean(&path, &f, &Want { copies: true, old: true, scripts: BTreeSet::new() }).unwrap(), at.elapsed().as_secs_f64());
    }
}
