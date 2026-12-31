//! xPatch: a plugin with what no order of the others can keep. Each record that two or more
//! plugins change is taken apart into its values, and each value is held against the original
//! (as `crate::values` does for Sort):
//!
//! - One plugin changed it: that is the value, wherever the plugin sits.
//! - Several added to the same list, or changed different numbers of one field: all of them.
//! - Several changed it to different things: the player's answer (`crate::beats`), and without one
//!   it stays as the load order has it, and is asked about.
//!
//! A plugin that needs another knows what it changes there, so its own value stands in the
//! other's place, the original one too. Only records that come out different from what the load
//! order gives are written. Land, paths, scripts and conversations are left to the player.

use crate::beats::Beats;
use crate::masters;
use crate::plugin_facts::masters as masters_of;
use crate::values::{self, hashed, Heads, Key, Source};
use fnv_esm::raw::{group_type, record_flags, write_nodes, write_subrecords, Group, GroupHeader, Node, Record, RecordHeader, Subrecord};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

/// The answers to single values, in the launcher's home.
pub const PICKS: &str = "which-value.txt";
/// The patches made here and what was written into them, in the launcher's home.
pub const MADE: &str = "xpatch.json";

/// The most plugins that can be masters of one.
const MOST: usize = 254;

/// The part of a record that is its Deleted and Initially Disabled flags.
const FLAGS: &str = "flags";
const FLAG_BITS: u32 = record_flags::DELETED | 0x800;

/// Kinds that are the player's to settle.
fn left_alone(kind: &[u8; 4]) -> bool {
    matches!(kind, b"LAND" | b"NAVM" | b"SCPT" | b"QUST" | b"DIAL" | b"INFO" | b"TERM" | b"WRLD")
}

/// Kinds made of blocks that belong together in ways not known here: one plugin's or another's.
fn one_piece(kind: &[u8; 4]) -> bool {
    matches!(kind, b"PACK" | b"PERK" | b"FACT" | b"BPTD" | b"REGN" | b"CLMT" | b"IDLE" | b"IDLM" | b"MESG" | b"CHAL" | b"SCOL" | b"DEBR" | b"IMAD" | b"RGDL")
}

/// What belongs with what: the part of the record a field is in, by the name of its first field.
fn part(kind: &[u8; 4], sig: &[u8; 4]) -> [u8; 4] {
    match (kind, sig) {
        (_, b"MODB" | b"MODT" | b"MODS" | b"MODD" | b"OBND") => *b"MODL",
        (_, b"MO2T" | b"MO2S" | b"MO2B") => *b"MOD2",
        (_, b"MO3T" | b"MO3S" | b"MO3B") => *b"MOD3",
        (_, b"MO4T" | b"MO4S" | b"MO4B") => *b"MOD4",
        (_, b"DSTD" | b"DMDL" | b"DMDT" | b"DSTF") => *b"DEST",
        (b"REFR" | b"ACHR" | b"ACRE", b"SCHR" | b"SCDA" | b"SCTX" | b"SLSD" | b"SCVR" | b"SCRO" | b"SCRV" | b"XPPA" | b"INAM") => *b"XPRD",
        (b"REFR", b"FNAM" | b"FULL" | b"TNAM" | b"WMI1") => *b"XMRK",
        (b"REFR", b"XAPR") => *b"XAPD",
        (b"REFR", b"XMBO" | b"XMBP" | b"XMBR") => *b"XPRM",
        (_, b"SCDA" | b"SCTX" | b"SLSD" | b"SCVR" | b"SCRO" | b"SCRV") => *b"SCHR",
        (_, b"FGGA" | b"FGTS") => *b"FGGS",
        (b"ALCH" | b"ENCH" | b"SPEL" | b"INGR", b"EFIT" | b"CTDA") => *b"EFID",
        (b"RCPE", b"RCQY" | b"RCOD") => *b"RCIL",
        (b"CREA", b"CSDI" | b"CSDC") => *b"CSDT",
        (_, other) => *other,
    }
}

/// Follows from another field, or is only a table: never a change by itself.
fn follows(sig: &[u8; 4]) -> bool {
    matches!(sig, b"OFST" | b"MODT" | b"MO2T" | b"MO3T" | b"MO4T" | b"DMDT" | b"OBND" | b"RCLR" | b"EDID")
}

/// How the entries of a list stand in a record.
#[derive(Clone, Copy, PartialEq)]
enum Entries {
    /// A field each, with the fields that belong to it after it.
    Fields,
    /// All in one field, a FormID each.
    Inside,
}

/// A list the game reads entry by entry, so what several plugins do to it can be put together.
fn list(kind: &[u8; 4], sig: &[u8; 4]) -> Option<Entries> {
    match (kind, sig) {
        (b"LVLI" | b"LVLN" | b"LVLC", b"LVLO") | (b"CONT" | b"NPC_" | b"CREA", b"CNTO") | (b"FLST", b"LNAM") | (b"NPC_" | b"CREA", b"SNAM" | b"SPLO") => Some(Entries::Fields),
        (b"CELL", b"XCLR") | (b"RACE", b"HNAM" | b"ENAM") => Some(Entries::Inside),
        _ => None,
    }
}

/// One plugin's version of a record.
struct Version {
    /// Its plugin, by the place in the list.
    from: usize,
    record: Record,
    subs: Vec<Subrecord>,
    /// The fields with FormIDs that mean the same in every plugin.
    plain: Vec<Vec<u8>>,
    /// Which part each field is in; empty for one that is in none.
    parts: Vec<String>,
    /// What each part holds.
    holds: BTreeMap<String, u64>,
}

/// The parts the fields of a record are in. A race has the same fields for each half of the body,
/// so those are told apart by what stands before them.
fn parts(kind: &[u8; 4], subs: &[Subrecord]) -> Vec<String> {
    let word = |sig: &[u8; 4]| String::from_utf8_lossy(sig).into_owned();
    if one_piece(kind) || left_alone(kind) {
        return vec!["record".to_string(); subs.len()];
    }
    if kind != b"RACE" {
        // An entry's own fields go with it.
        return subs.iter().map(|s| if &s.sig == b"COED" { if matches!(kind, b"LVLI" | b"LVLN" | b"LVLC") { "LVLO".into() } else { "CNTO".into() } } else { word(&part(kind, &s.sig)) }).collect();
    }
    let (mut half, mut sex, mut piece) = ("", "", String::new());
    subs.iter()
        .map(|s| {
            match &s.sig {
                b"NAM0" => (half, sex, piece) = ("head", "", String::new()),
                b"NAM1" => (half, sex, piece) = ("body", "", String::new()),
                b"HNAM" => (half, sex, piece) = ("face", "", String::new()),
                b"MNAM" if !half.is_empty() => (sex, piece) = ("male", String::new()),
                b"FNAM" if !half.is_empty() => (sex, piece) = ("female", String::new()),
                b"INDX" => piece = s.data.first().map(|n| format!(" {n}")).unwrap_or_default(),
                _ => {}
            }
            let name = word(&part(kind, &s.sig));
            if half.is_empty() || matches!(&s.sig, b"HNAM" | b"ENAM") { name } else { format!("{sex} {half}{piece} {name}").trim().to_string() }
        })
        .collect()
}

/// The last word of a part's name: the field it is named after.
fn field_of(part: &str) -> [u8; 4] {
    let last = part.rsplit(' ').next().unwrap_or_default().as_bytes();
    last.try_into().unwrap_or(*b"    ")
}

/// A FormID that is the same number in every plugin that has the same masters by name.
fn same(names: &[u32], id: u32) -> u32 {
    let who = names[((id >> 24) as usize).min(names.len() - 1)];
    (who ^ (id & 0x00FF_FFFF)).max(1)
}

fn name_marks(masters: &[String], own: &str) -> Vec<u32> {
    masters.iter().map(String::as_str).chain([own]).map(|n| n.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b.to_ascii_lowercase())).wrapping_mul(0x0100_0193)) << 1).collect()
}

fn version(from: usize, record: Record, marks: &[u32]) -> Option<Version> {
    let subs = record.subrecords().ok()?;
    let kind = record.header.sig;
    let plain: Vec<Vec<u8>> = masters::plain(&record, marks.len() - 1, &|id| same(marks, id))?.into_iter().map(|(_, d)| d).collect();
    let parts = parts(&kind, &subs);
    let mut all: BTreeMap<String, Vec<Vec<u8>>> = BTreeMap::new();
    for ((s, data), part) in subs.iter().zip(&plain).zip(&parts).filter(|((s, _), _)| !follows(&s.sig)) {
        let mut data = data.clone();
        // The upper bits of a cell's flags are whatever was in memory.
        if (&kind, &s.sig) == (b"CELL", b"XCLC") && data.len() > 8 {
            data.truncate(9);
            data[8] &= 15;
        }
        if list(&kind, &s.sig) == Some(Entries::Inside) {
            let mut ids: Vec<[u8; 4]> = data.as_chunks::<4>().0.to_vec();
            ids.sort_unstable();
            data = ids.concat();
        }
        all.entry(part.clone()).or_default().push([&s.sig[..], &data].concat());
    }
    let mut holds: BTreeMap<String, u64> = all
        .into_iter()
        .map(|(part, mut fields)| {
            if list(&kind, &field_of(&part)) == Some(Entries::Fields) {
                fields.sort_unstable();
            }
            (part, hashed(&fields))
        })
        .collect();
    let off = record.header.flags & FLAG_BITS;
    if off != 0 {
        holds.insert(FLAGS.into(), u64::from(off));
    }
    Some(Version { from, record, subs, plain, parts, holds })
}

impl Version {
    /// A list's entries: what each is, and the fields it stands in.
    fn entries(&self, part: &str, how: Entries) -> Vec<(Vec<u8>, usize, usize)> {
        let sig = field_of(part);
        let mut out = Vec::new();
        for (i, s) in self.subs.iter().enumerate().filter(|(i, _)| self.parts[*i] == part) {
            match how {
                Entries::Inside => out.extend(self.plain[i].as_chunks::<4>().0.iter().enumerate().map(|(n, w)| (w.to_vec(), i, n))),
                Entries::Fields if s.sig == sig => out.push((self.plain[i].clone(), i, 0)),
                Entries::Fields => {
                    if let Some(last) = out.last_mut() {
                        last.0.extend(&self.plain[i]);
                    }
                }
            }
        }
        out
    }
}

struct Rec {
    /// The record as its maker has it, and each plugin's version of it, in the load order.
    original: Version,
    changed: Vec<Version>,
}

impl Rec {
    fn last(&self) -> &Version {
        self.changed.last().unwrap_or(&self.original)
    }
}

/// Everything read from the plugins. Working out what the answers come to needs no file again.
pub struct Loaded {
    list: Vec<Source>,
    heads: Vec<Option<Heads>>,
    /// By number: the plugins, then masters that are not among them.
    names: Vec<String>,
    /// By plugin: the ones it needs.
    needs: Vec<HashSet<usize>>,
    recs: BTreeMap<Key, Rec>,
    /// Records that one after the patch has: whatever stands here, that one counts.
    pub covered: usize,
    /// Records that could not be read.
    pub unread: usize,
}

/// Where a part of the patch's record comes from.
#[derive(Clone, Debug, PartialEq)]
enum Choice {
    /// The version of `changed` at this place, or the original.
    From(Option<usize>),
    /// The last version's list, with these entries out and these in (version, field, place in it).
    List { out: Vec<Vec<u8>>, add: Vec<(usize, usize, usize)> },
    /// Of the last version's numbers, those that one of these changed.
    Numbers(Vec<usize>),
}

/// A value that two or more plugins changed to different things.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub key: Key,
    pub part: String,
    pub record: String,
    pub field: String,
    /// The plugins, by their places in the list, and what each wants.
    pub who: Vec<usize>,
    pub wants: Vec<String>,
    /// The one the patch has, of `who`.
    pub now: usize,
    /// The player said so.
    pub answered: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Values that only one plugin changed, and a later one had put back.
    pub back: usize,
    pub lists: usize,
    pub numbers: usize,
    /// Values settled by an answer or by the rule for fixes, against the load order.
    pub answered: usize,
}

pub struct Plan {
    recs: BTreeMap<Key, BTreeMap<String, Choice>>,
    pub questions: Vec<Question>,
    pub counts: Counts,
    /// Left to the player: the kind, and the records that two or more plugins changed.
    pub left: BTreeMap<String, usize>,
}

impl Plan {
    /// How many records a patch for these two plugins holds, or for all of them.
    pub fn records(&self, loaded: &Loaded, only: Option<(usize, usize)>) -> usize {
        self.recs.keys().filter(|k| loaded.of_pair(**k, only)).count()
    }
}

/// The answers to single values: the record's plugin and number, the part, and who wins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picks(pub BTreeMap<(String, u32, String), String>);

impl Picks {
    pub fn read(text: &str) -> Picks {
        let line = |l: &str| {
            let mut p = l.split('\t');
            let (plugin, id, part, winner) = (p.next()?, p.next()?, p.next()?, p.next()?);
            Some(((plugin.to_lowercase(), u32::from_str_radix(id, 16).ok()?, part.to_string()), winner.to_lowercase()))
        };
        Picks(text.trim_start_matches('\u{feff}').lines().filter_map(line).collect())
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|((plugin, id, part), winner)| format!("{plugin}\t{id:06X}\t{part}\t{winner}\n")).collect()
    }
}

/// A patch made here: the mod it is in, and each record written, by its plugin and number, with
/// what was written. One that was changed since is the player's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub owner: String,
    /// The whole plugin was made here, so it is made anew each time.
    pub whole: bool,
    pub records: BTreeMap<String, String>,
}

pub fn read_made(home: &Path) -> BTreeMap<String, Made> {
    std::fs::read(home.join(MADE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn write_made(home: &Path, made: &BTreeMap<String, Made>) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(made).map_err(|e| e.to_string())?;
    fnv_install::write_whole(&home.join(MADE), &text).map_err(|e| e.to_string())
}

/// Reads what is to be patched. `list`: the plugins before the patch, in order. `after`: those the
/// player keeps below it, whose records are theirs.
pub fn load(list: Vec<Source>, after: &[Source]) -> Result<Loaded, String> {
    if list.len() > MOST {
        return Err(format!("A patch can build on {MOST} plugins at most, and you have {} on.", list.len()));
    }
    let numbers = values::numbers(&list);
    let mut names = vec![String::new(); numbers.len()];
    for (name, &i) in &numbers {
        names[i as usize].clone_from(name);
    }
    let id_of = |name: &str| numbers.get(name).copied().unwrap_or(u32::MAX);
    let skip = |kind: &[u8; 4]| matches!(kind, b"NAVI" | b"TES4" | b"GRUP");
    let heads: Vec<Option<Heads>> = values::spread(list.len(), |i| values::heads(&list[i], &id_of, &skip));
    let (mut once, mut wanted) = (HashSet::new(), HashSet::new());
    for (_, heads) in list.iter().zip(&heads).filter(|(s, _)| !s.own) {
        for r in heads.iter().flat_map(|h| &h.records).filter(|r| !r.made) {
            if !once.insert(r.key) {
                wanted.insert(r.key);
            }
        }
    }
    drop(once);
    let before = wanted.len();
    for h in values::spread(after.len(), |i| values::heads(&after[i], &id_of, &skip)).iter().flatten() {
        h.records.iter().filter(|r| !r.made).for_each(|r| {
            wanted.remove(&r.key);
        });
    }
    let covered = before - wanted.len();
    let found = values::spread(list.len(), |i| {
        let mut out = Vec::new();
        if let Some(h) = &heads[i] {
            let own: Vec<String> = h.ids[..h.ids.len() - 1].iter().map(|&n| names.get(n as usize).cloned().unwrap_or_default()).collect();
            let marks = name_marks(&own, &list[i].name);
            values::records(&list[i], h, &wanted, &mut |r, record| out.push((r.key, r.made, version(i, record, &marks))));
        }
        out
    });
    let mut parts: BTreeMap<Key, (Option<Version>, Vec<Version>, bool)> = BTreeMap::new();
    for (i, records) in found.into_iter().enumerate() {
        for (key, made, version) in records {
            let at = parts.entry(key).or_default();
            match version {
                // The game's own add-ons change its records too: the last of them is the original.
                Some(v) if list[i].own || made => at.0 = Some(v),
                Some(v) => at.1.push(v),
                None => at.2 = true,
            }
        }
    }
    let mut unread = 0;
    let recs = parts
        .into_iter()
        .filter_map(|(key, (original, changed, bad))| {
            unread += usize::from(bad);
            Some((key, Rec { original: original.filter(|_| !bad && changed.len() > 1)?, changed }))
        })
        .collect();
    let needs = heads.iter().map(|h| h.iter().flat_map(|h| &h.ids[..h.ids.len() - 1]).map(|&n| n as usize).collect()).collect();
    Ok(Loaded { list, heads, names, needs, recs, covered, unread })
}

/// A value in a few words. FormIDs stand as the plugin has them.
fn words(kind: &[u8; 4], v: &Version, original: &Version, part: &str) -> String {
    if part == FLAGS {
        return match v.record.header.flags & FLAG_BITS {
            0 => "there".into(),
            f if f & record_flags::DELETED != 0 => "deleted".into(),
            _ => "switched off".into(),
        };
    }
    if part == "record" {
        return "its whole version".into();
    }
    let mut out = Vec::new();
    let mut left = v.subs.iter().enumerate().filter(|(i, s)| v.parts[*i] == part && !follows(&s.sig));
    for (i, s) in left.by_ref().take(3) {
        let was = original.subs.iter().enumerate().find(|(j, o)| original.parts[*j] == part && o.sig == s.sig);
        if was.is_some_and(|(j, _)| original.plain[j] == v.plain[i]) {
            continue;
        }
        let brief = |v: &serde_json::Value| {
            let text = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            if text.chars().count() > 60 { format!("{}…", text.chars().take(60).collect::<String>()) } else { text }
        };
        match (masters::shown(kind, s), was.and_then(|(_, o)| masters::shown(kind, o))) {
            // Of many numbers, those that were changed.
            (Some(serde_json::Value::Object(now)), was) => {
                let was = was.as_ref().and_then(|w| w.as_object());
                let mut changed = now.iter().filter(|(name, x)| was.is_none_or(|w| w.get(*name) != Some(x)));
                out.extend(changed.by_ref().take(4).map(|(name, x)| format!("{} {}", name.replace('_', " "), brief(x))));
                if changed.next().is_some() {
                    out.push("more".into());
                }
            }
            (Some(x), _) => out.push(brief(&x)),
            (None, _) => out.push(format!("{} bytes", s.data.len())),
        }
    }
    if left.next().is_some() {
        out.push("more".into());
    }
    if out.is_empty() { "none".into() } else { out.join(", ") }
}

impl Loaded {
    pub fn plugin(&self, i: usize) -> &str {
        self.list.get(i).map_or("", |s| s.name.as_str())
    }

    /// Its file's name as it is written.
    pub fn file(&self, i: usize) -> String {
        self.list.get(i).and_then(|s| s.path.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub fn place(&self, key: Key) -> (String, u32) {
        (self.names.get((key >> 24) as usize).cloned().unwrap_or_default(), (key & 0x00FF_FFFF) as u32)
    }

    fn of_pair(&self, key: Key, only: Option<(usize, usize)>) -> bool {
        only.is_none_or(|(a, b)| self.recs.get(&key).is_some_and(|r| [a, b].iter().all(|x| r.changed.iter().any(|v| v.from == *x))))
    }

    /// Works out every record. `fixes`: the plugins that mend the game itself, which give way to
    /// any other.
    pub fn plan(&self, beats: &Beats, picks: &Picks, fixes: &HashSet<usize>) -> Plan {
        let mut out = Plan { recs: BTreeMap::new(), questions: Vec::new(), counts: Counts::default(), left: BTreeMap::new() };
        for (&key, rec) in &self.recs {
            let kind = rec.original.record.header.sig;
            let mut choices = BTreeMap::new();
            let names: BTreeSet<&String> = rec.changed.iter().flat_map(|v| v.holds.keys()).chain(rec.original.holds.keys()).collect();
            // A record that is deleted has nothing else worth a choice.
            let flags = names.iter().find(|n| n.as_str() == FLAGS).map(|n| self.settle(key, rec, n, beats, picks, fixes));
            let gone = flags.as_ref().and_then(|(who, _)| rec.changed.get((*who)?)).is_some_and(|v| v.record.header.flags & record_flags::DELETED != 0);
            for name in names.into_iter().filter(|n| !gone || n.as_str() == FLAGS) {
                let (who, how) = self.settle(key, rec, name, beats, picks, fixes);
                if left_alone(&kind) {
                    if matches!(how, How::Asked(_)) {
                        *out.left.entry(String::from_utf8_lossy(&kind).into_owned()).or_default() += 1;
                    }
                    continue;
                }
                let last = rec.changed.len() - 1;
                let stands = rec.last().holds.get(name);
                let is = |i: Option<usize>| i.map_or(&rec.original, |i| &rec.changed[i]).holds.get(name);
                match how {
                    How::List { out: gone, add } => {
                        if !gone.is_empty() || !add.is_empty() {
                            choices.insert(name.clone(), Choice::List { out: gone, add });
                            out.counts.lists += 1;
                        }
                    }
                    How::Numbers(all) => {
                        choices.insert(name.clone(), Choice::Numbers(all));
                        out.counts.numbers += 1;
                    }
                    How::Alone | How::Ruled => {
                        if is(who) != stands {
                            choices.insert(name.clone(), Choice::From(who));
                            if how == How::Alone { out.counts.back += 1 } else { out.counts.answered += 1 }
                        }
                    }
                    How::Asked(all) => {
                        if is(who) != stands && who != Some(last) {
                            choices.insert(name.clone(), Choice::From(who));
                            out.counts.back += 1;
                        }
                        out.questions.push(self.question(key, rec, name, &all, who, false));
                    }
                    How::Said(all) => {
                        if is(who) != stands {
                            choices.insert(name.clone(), Choice::From(who));
                            out.counts.answered += 1;
                        }
                        out.questions.push(self.question(key, rec, name, &all, who, true));
                    }
                }
            }
            if !choices.is_empty() {
                out.recs.insert(key, choices);
            }
        }
        out
    }

    fn question(&self, key: Key, rec: &Rec, part: &str, all: &[usize], who: Option<usize>, answered: bool) -> Question {
        let kind = rec.original.record.header.sig;
        let named = rec.changed.iter().chain([&rec.original]).rev().map(|v| masters::record_name(&v.record, &v.subs)).next().unwrap_or_default();
        let field = match part {
            FLAGS => "Whether it's there".to_string(),
            "record" => "The whole record".to_string(),
            _ => {
                let sig = field_of(part);
                let before = part.strip_suffix(&String::from_utf8_lossy(&sig).into_owned()).unwrap_or_default().trim();
                let name = masters::field_name(&kind, &sig).replace('_', " ");
                if before.is_empty() { name } else { format!("{before}: {name}") }
            }
        };
        Question {
            key,
            part: part.to_string(),
            record: named,
            field,
            who: all.iter().map(|&i| rec.changed[i].from).collect(),
            wants: all.iter().map(|&i| words(&kind, &rec.changed[i], &rec.original, part)).collect(),
            now: all.iter().position(|&i| Some(i) == who).unwrap_or(all.len() - 1),
            answered,
        }
    }

    /// Whose value one part of a record gets, and how that came about.
    fn settle(&self, key: Key, rec: &Rec, part: &str, beats: &Beats, picks: &Picks, fixes: &HashSet<usize>) -> (Option<usize>, How) {
        let original = rec.original.holds.get(part);
        let of = |i: usize| rec.changed[i].holds.get(part);
        // One that needs another has seen its value: what it has instead is meant.
        let mut left: Vec<usize> = Vec::new();
        for i in 0..rec.changed.len() {
            let over: Vec<usize> = left.iter().copied().filter(|&l| self.needs[rec.changed[i].from].contains(&rec.changed[l].from)).collect();
            if of(i) != original || !over.is_empty() {
                left.retain(|l| !over.contains(l));
                left.push(i);
            }
        }
        // The same value twice is one, the later plugin's.
        let mut all: Vec<usize> = Vec::new();
        for &i in &left {
            all.retain(|&a| of(a) != of(i));
            all.push(i);
        }
        match all.as_slice() {
            [] => return (None, How::Alone),
            [one] => return (Some(*one), How::Alone),
            _ => {}
        }
        let name = |i: usize| self.file(rec.changed[i].from);
        let (plugin, id) = self.place(key);
        if let Some(winner) = picks.0.get(&(plugin, id, part.to_string())).and_then(|w| all.iter().copied().find(|&i| name(i).to_lowercase() == *w)) {
            return (Some(winner), How::Said(all));
        }
        let kind = rec.original.record.header.sig;
        let sig = field_of(part);
        if let Some(how) = list(&kind, &sig) {
            if let Some(both) = together(rec, part, how, &all) {
                return (all.last().copied(), both);
            }
        }
        if masters::is_numbers(&kind, &sig) && !(sig == *b"DATA" && matches!(&kind, b"REFR" | b"ACHR" | b"ACRE" | b"PGRE" | b"PMIS" | b"PBEA")) && apart(rec, part, &all) {
            return (all.last().copied(), How::Numbers(all));
        }
        let beaten = |i: usize| all.iter().any(|&o| o != i && beats.says(&name(o), &name(i)) == Some(true));
        let still: Vec<usize> = all.iter().copied().filter(|&i| !beaten(i)).collect();
        if let [one] = still.as_slice() {
            return (Some(*one), How::Said(all));
        }
        let others: Vec<usize> = all.iter().copied().filter(|&i| !fixes.contains(&rec.changed[i].from)).collect();
        if let [one] = others.as_slice() {
            return (Some(*one), How::Ruled);
        }
        let all = if others.is_empty() { all } else { others };
        // Unasked, it is as the load order has it: the last one that changed it.
        (all.last().copied(), How::Asked(all))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum How {
    /// Nobody else changed it.
    Alone,
    /// Only a plugin that mends the game wanted it otherwise.
    Ruled,
    List { out: Vec<Vec<u8>>, add: Vec<(usize, usize, usize)> },
    Numbers(Vec<usize>),
    Said(Vec<usize>),
    Asked(Vec<usize>),
}

/// The list with what each of `all` took out and put in. None when two of them did different
/// things about the same entry.
fn together(rec: &Rec, part: &str, how: Entries, all: &[usize]) -> Option<How> {
    type Tally = BTreeMap<Vec<u8>, i64>;
    let count = |v: &Version| {
        let mut out = Tally::new();
        v.entries(part, how).into_iter().for_each(|(e, ..)| *out.entry(e).or_default() += 1);
        out
    };
    // What an entry is about: the thing in it, whatever its level or number.
    let about = |e: &[u8]| -> Vec<u8> { if part == "LVLO" { e.get(4..8).unwrap_or(e).to_vec() } else { e.get(..4).unwrap_or(e).to_vec() } };
    let original = count(&rec.original);
    let mut want: BTreeMap<Vec<u8>, (Tally, usize)> = BTreeMap::new();
    for &i in all {
        let mine = count(&rec.changed[i]);
        let mut diff: BTreeMap<Vec<u8>, Tally> = BTreeMap::new();
        for e in original.keys().chain(mine.keys()).collect::<BTreeSet<_>>() {
            let by = mine.get(e).copied().unwrap_or(0) - original.get(e).copied().unwrap_or(0);
            if by != 0 {
                diff.entry(about(e)).or_default().insert(e.clone(), by);
            }
        }
        for (what, d) in diff {
            if want.get(&what).is_some_and(|(other, _)| *other != d) {
                return None;
            }
            want.entry(what).or_insert((d, i));
        }
    }
    // From the last version, which may be none of them and have the original's.
    let last = count(rec.last());
    let (mut out, mut add) = (Vec::new(), Vec::new());
    for (d, from) in want.values() {
        for (e, by) in d {
            let goal = original.get(e).copied().unwrap_or(0) + by;
            let now = last.get(e).copied().unwrap_or(0);
            for _ in goal..now {
                out.push(e.clone());
            }
            let mut there = rec.changed[*from].entries(part, how).into_iter().filter(|(x, ..)| x == e);
            for _ in now..goal {
                let (_, field, at) = there.next()?;
                add.push((*from, field, at));
            }
        }
    }
    // The order they stand in where they come from.
    add.sort_unstable();
    Some(How::List { out, add })
}

/// The single field of a part, and what it holds.
fn only_field(v: &Version, part: &str) -> Option<usize> {
    let mut all = (0..v.subs.len()).filter(|&i| v.parts[i] == part && !follows(&v.subs[i].sig));
    let one = all.next()?;
    all.next().is_none().then_some(one)
}

/// Whether all of them changed different numbers of the field.
fn apart(rec: &Rec, part: &str, all: &[usize]) -> bool {
    let field = |v: &Version| only_field(v, part).map(|i| v.plain[i].clone());
    let Some(original) = field(&rec.original).filter(|d| d.len() >= 8 && d.len().is_multiple_of(4)) else { return false };
    let mut taken = vec![false; original.len() / 4];
    for &i in all {
        let Some(mine) = field(&rec.changed[i]).filter(|d| d.len() == original.len()) else { return false };
        for (at, (a, b)) in original.as_chunks::<4>().0.iter().zip(mine.as_chunks::<4>().0).enumerate() {
            if a != b && std::mem::replace(&mut taken[at], true) {
                return false;
            }
        }
    }
    // The numbers have to be where the plugins' own files have them: a FormID there is mapped alone.
    true
}

/// A plugin that is written into: one the player has.
pub struct Target<'a> {
    pub bytes: &'a [u8],
    /// What was written into it from here before.
    pub made: Option<&'a Made>,
}

pub struct Written {
    pub bytes: Vec<u8>,
    pub masters: Vec<String>,
    /// The records from here, for [`Made`].
    pub records: BTreeMap<String, String>,
    /// Records the player has in the patch already, which stay as they are.
    pub kept: usize,
}

fn owner_label(kind: i32) -> bool {
    matches!(kind, group_type::WORLD_CHILDREN | group_type::CELL_CHILDREN)
}

fn form_label(kind: i32) -> bool {
    owner_label(kind) || matches!(kind, group_type::TOPIC_CHILDREN | group_type::CELL_PERSISTENT_CHILDREN | group_type::CELL_TEMPORARY_CHILDREN | group_type::CELL_VISIBLE_DISTANT_CHILDREN)
}

fn group_of(h: &[u8; 24]) -> GroupHeader {
    GroupHeader { size: 0, label: [h[8], h[9], h[10], h[11]], group_type: values::number(h, 12) as i32, stamp: 0, unknown1: 0, version: 0, unknown2: 0 }
}

fn made_record(mut header: RecordHeader, subs: &[Subrecord]) -> Record {
    let raw = write_subrecords(subs);
    header.data_size = raw.len() as u32;
    header.flags &= !record_flags::COMPRESSED;
    Record { header, raw: raw.into(), offset: 0 }
}

/// Which masters the patch gets, and the number of each.
struct Numbers {
    /// By plugin number: found in the first pass, given in the second.
    used: RefCell<BTreeSet<usize>>,
    given: Option<Vec<Option<u32>>>,
}

impl Numbers {
    fn of(&self, plugin: usize, low: u32) -> u32 {
        self.used.borrow_mut().insert(plugin);
        self.given.as_ref().and_then(|g| g.get(plugin).copied().flatten()).unwrap_or(0) << 24 | low
    }
}

/// The part of the tree a record goes in, made where it is missing. A group stands right after the
/// record it belongs to.
fn insert(nodes: &mut Vec<Node>, chain: &[(GroupHeader, Option<Record>)], leaf: Record) {
    let place = |nodes: &[Node], id: u32| nodes.iter().position(|n| matches!(n, Node::Record(r) if r.header.form_id == id));
    let Some(((head, owner), rest)) = chain.split_first() else {
        match place(nodes, leaf.header.form_id) {
            Some(i) => nodes[i] = Node::Record(leaf),
            None => nodes.push(Node::Record(leaf)),
        }
        return;
    };
    let at = nodes.iter().position(|n| matches!(n, Node::Group(g) if g.header.group_type == head.group_type && g.header.label == head.label)).unwrap_or_else(|| {
        let at = match owner {
            Some(o) => place(nodes, o.header.form_id).unwrap_or_else(|| {
                nodes.push(Node::Record(o.clone()));
                nodes.len() - 1
            }) + 1,
            None => nodes.len(),
        };
        nodes.insert(at, Node::Group(Group { header: head.clone(), children: Vec::new(), offset: 0 }));
        at
    });
    if let Node::Group(g) = &mut nodes[at] {
        insert(&mut g.children, rest, leaf);
    }
}

/// Puts `fresh` in the place of the record of its number.
fn replace(nodes: &mut [Node], fresh: &Record) {
    for n in nodes {
        match n {
            Node::Record(r) if r.header.form_id == fresh.header.form_id => *r = fresh.clone(),
            Node::Record(_) => {}
            Node::Group(g) => replace(&mut g.children, fresh),
        }
    }
}

fn count(nodes: &[Node]) -> usize {
    nodes.iter().map(|n| if let Node::Group(g) = n { 1 + count(&g.children) } else { 1 }).sum()
}

/// A cell's own groups in the order the game's files have them: what is always loaded, what is
/// seen from far, and the rest.
fn in_order(nodes: &mut [Node]) {
    for n in nodes.iter_mut() {
        if let Node::Group(g) = n {
            if g.header.group_type == group_type::CELL_CHILDREN {
                g.children.sort_by_key(|c| match c {
                    Node::Group(c) => [group_type::CELL_PERSISTENT_CHILDREN, group_type::CELL_VISIBLE_DISTANT_CHILDREN].iter().position(|t| *t == c.header.group_type).unwrap_or(2),
                    Node::Record(_) => 0,
                });
            }
            in_order(&mut g.children);
        }
    }
}

fn zero_ended(text: &str) -> Vec<u8> {
    let page = fnv_util::text::code_page();
    let mut out = page.encode(text).unwrap_or_else(|| text.bytes().filter(u8::is_ascii).collect());
    out.push(0);
    out
}

fn sub(sig: &[u8; 4], data: impl Into<Vec<u8>>) -> Subrecord {
    Subrecord { sig: *sig, data: data.into(), extended: false }
}

/// What a record holds whatever its plugin's masters are, for [`Made`].
fn print_of(record: &Record, masters: &[String], own: &str) -> Option<String> {
    let marks = name_marks(masters, own);
    let plain = masters::plain(record, masters.len(), &|id| same(&marks, id))?;
    // Not `hashed`: this one is kept, and has to be the same in every version of the launcher.
    let bytes = plain.iter().flat_map(|(sig, d)| sig.iter().chain(d).copied()).chain((record.header.flags & !record_flags::COMPRESSED).to_le_bytes());
    Some(format!("{:016x}", bytes.fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))))
}

fn place_name(plugin: &str, low: u32) -> String {
    format!("{plugin}|{low:06X}")
}

impl Loaded {
    fn carry(&self, v: &Version, field: usize, numbers: &Numbers) -> Result<Vec<u8>, String> {
        let heads = self.heads[v.from].as_ref().ok_or("A plugin could not be read.")?;
        let count = heads.ids.len() - 1;
        masters::carried(&v.record, &v.subs, field, count, &|id| numbers.of(heads.ids[((id >> 24) as usize).min(count)] as usize, id & 0x00FF_FFFF))
    }

    /// A record as the patch has it: the last version, with its parts from where `choices` says.
    fn composed(&self, key: Key, rec: &Rec, choices: Option<&BTreeMap<String, Choice>>, numbers: &Numbers) -> Result<Record, String> {
        let last = rec.last();
        // Each field with the part it is in and, for a list's entries, what it is.
        let mut out: Vec<(Subrecord, String)> = Vec::new();
        for (i, s) in last.subs.iter().enumerate().filter(|(_, s)| &s.sig != b"OFST") {
            out.push((Subrecord { data: self.carry(last, i, numbers)?, ..s.clone() }, last.parts[i].clone()));
        }
        let mut header = last.record.header.clone();
        for (part, choice) in choices.into_iter().flatten() {
            match choice {
                Choice::From(who) => {
                    let v = who.map_or(&rec.original, |i| &rec.changed[i]);
                    if part == FLAGS {
                        header.flags = header.flags & !FLAG_BITS | v.record.header.flags & FLAG_BITS;
                        continue;
                    }
                    let gone = out.iter().position(|(_, p)| p == part);
                    out.retain(|(_, p)| p != part);
                    // Each goes after what stands before it where it comes from.
                    let mut at = 0;
                    let mut placed = false;
                    for (i, s) in v.subs.iter().enumerate().filter(|(_, s)| &s.sig != b"OFST") {
                        if v.parts[i] == *part {
                            if !placed && at == 0 {
                                at = gone.unwrap_or(0).min(out.len());
                            }
                            out.insert(at, (Subrecord { data: self.carry(v, i, numbers)?, ..s.clone() }, part.clone()));
                            at += 1;
                            placed = true;
                        } else if let Some(there) = out.iter().rposition(|(o, p)| *p == v.parts[i] && o.sig == s.sig) {
                            at = at.max(there + 1);
                        }
                    }
                }
                Choice::List { out: gone, add } => self.put_together(rec, part, gone, add, numbers, &mut out)?,
                Choice::Numbers(all) => {
                    let field = only_field(&rec.original, part).ok_or("A field changed while the patch was made.")?;
                    let Some((there, _)) = out.iter_mut().find(|(s, p)| p == part && !follows(&s.sig)) else { continue };
                    for &i in all {
                        let v = &rec.changed[i];
                        let mine = only_field(v, part).ok_or("A field changed while the patch was made.")?;
                        let carried = self.carry(v, mine, numbers)?;
                        for at in (0..carried.len().min(there.data.len())).step_by(4) {
                            if v.plain[mine][at..at + 4] != rec.original.plain[field][at..at + 4] {
                                there.data[at..at + 4].copy_from_slice(&carried[at..at + 4]);
                            }
                        }
                    }
                }
            }
        }
        let (plugin, low) = ((key >> 24) as usize, (key & 0x00FF_FFFF) as u32);
        header.form_id = numbers.of(plugin, low);
        let subs: Vec<Subrecord> = out.into_iter().map(|(s, _)| s).collect();
        Ok(made_record(header, &subs))
    }

    /// Takes entries out of a list in `out` and puts the others' in, at its end.
    fn put_together(&self, rec: &Rec, part: &str, gone: &[Vec<u8>], add: &[(usize, usize, usize)], numbers: &Numbers, out: &mut Vec<(Subrecord, String)>) -> Result<(), String> {
        let last = rec.last();
        let kind = rec.original.record.header.sig;
        let sig = field_of(part);
        let how = list(&kind, &sig).ok_or("A list changed while the patch was made.")?;
        let mut gone = gone.to_vec();
        let mut drop: Vec<(usize, usize)> = Vec::new();
        for (e, field, at) in last.entries(part, how).into_iter().rev() {
            if let Some(i) = gone.iter().position(|g| *g == e) {
                gone.remove(i);
                drop.push((field, at));
            }
        }
        // The last version's fields stand in `out` in their order, but for the ones left out there.
        let places: Vec<usize> = last.subs.iter().enumerate().filter(|(_, s)| &s.sig != b"OFST").map(|(i, _)| i).collect();
        let mine: Vec<usize> = (0..out.len()).filter(|&i| out[i].1 == part).collect();
        let field_at = |field: usize| {
            let nth = places.iter().filter(|&&i| last.parts[i] == part).position(|&i| i == field)?;
            mine.get(nth).copied()
        };
        if how == Entries::Inside {
            let mut words: Vec<[u8; 4]> = Vec::new();
            for &(from, field, at) in add {
                words.extend(self.carry(&rec.changed[from], field, numbers)?.as_chunks::<4>().0.get(at));
            }
            if let Some(&i) = mine.first() {
                let kept = out[i].0.data.as_chunks::<4>().0.iter().enumerate().filter(|(n, _)| !drop.iter().any(|(_, at)| at == n)).map(|(_, w)| *w);
                out[i].0.data = kept.chain(words).collect::<Vec<_>>().concat();
            } else if !words.is_empty() {
                let from = &rec.changed[add[0].0];
                let at = from.parts.iter().position(|p| p == part).and_then(|i| (0..i).rev().find_map(|b| out.iter().rposition(|(o, p)| *p == from.parts[b] && o.sig == from.subs[b].sig))).map_or(out.len(), |i| i + 1);
                out.insert(at, (sub(&sig, words.concat()), part.to_string()));
            }
            return Ok(());
        }
        // An entry's own fields go with it: up to the next entry's.
        let after = |v: &Version, field: usize| (field + 1..v.subs.len()).take_while(|&i| v.parts[i] == part && v.subs[i].sig != sig).last().unwrap_or(field);
        let mut dead: Vec<usize> = drop.iter().flat_map(|&(field, _)| field..=after(last, field)).filter_map(&field_at).collect();
        let end = mine.last().map(|i| i + 1);
        let mut fresh = Vec::new();
        for &(from, field, _) in add {
            let v = &rec.changed[from];
            for i in field..=after(v, field) {
                fresh.push((Subrecord { data: self.carry(v, i, numbers)?, ..v.subs[i].clone() }, part.to_string()));
            }
        }
        let end = end.unwrap_or_else(|| {
            let Some(from) = add.first().map(|a| &rec.changed[a.0]) else { return out.len() };
            from.parts.iter().position(|p| p == part).and_then(|i| (0..i).rev().find_map(|b| out.iter().rposition(|(o, p)| *p == from.parts[b] && o.sig == from.subs[b].sig))).map_or(out.len(), |i| i + 1)
        });
        for (n, f) in fresh.into_iter().enumerate() {
            out.insert(end + n, f);
        }
        dead.sort_unstable();
        dead.dedup();
        for i in dead.into_iter().rev() {
            out.remove(i);
        }
        Ok(())
    }

    /// The last version of a record that is in the patch only because others are in it.
    fn owner(&self, key: Key, plan: &Plan, numbers: &Numbers) -> Result<Record, String> {
        if let Some(rec) = self.recs.get(&key) {
            return self.composed(key, rec, plan.recs.get(&key), numbers);
        }
        for (i, heads) in self.heads.iter().enumerate().rev() {
            let Some(heads) = heads.as_ref().filter(|h| h.records.iter().any(|r| r.key == key)) else { continue };
            let mut found = None;
            values::records(&self.list[i], heads, &HashSet::from([key]), &mut |_, r| found = Some(r));
            let v = found.and_then(|r| version(i, r, &vec![0; heads.ids.len()])).ok_or("A cell could not be read.")?;
            return self.composed(key, &Rec { original: v, changed: Vec::new() }, None, numbers);
        }
        Err(format!("{:06X} of {} is in no plugin.", key & 0x00FF_FFFF, self.place(key).0))
    }

    fn pass(&self, plan: &Plan, only: Option<(usize, usize)>, target: Option<&Aimed>, numbers: &Numbers, owners: &mut HashMap<Key, Record>) -> Result<(Vec<Node>, usize), String> {
        let (mut root, mut kept) = (Vec::new(), 0);
        if let Some(t) = target {
            root = t.carried(numbers)?;
            for &key in t.stayed.borrow().iter() {
                let fresh = self.owner(key, plan, numbers)?;
                replace(&mut root, &fresh);
            }
        }
        let mut by_plugin: BTreeMap<usize, Vec<Key>> = BTreeMap::new();
        for key in plan.recs.keys().filter(|k| self.of_pair(**k, only)) {
            if target.is_some_and(|t| t.theirs.contains(key)) {
                kept += 1;
                continue;
            }
            by_plugin.entry(self.recs[key].last().from).or_default().push(*key);
        }
        for (plugin, keys) in by_plugin {
            let heads = self.heads[plugin].as_ref().ok_or("A plugin could not be read.")?;
            let wanted: HashSet<Key> = keys.into_iter().collect();
            for r in heads.records.iter().filter(|r| wanted.contains(&r.key)) {
                let mut chain = Vec::new();
                let mut at = r.group;
                while let Some((head, above)) = at.and_then(|i| heads.groups.get(i as usize)) {
                    let mut g = group_of(head);
                    let mut owner = None;
                    if form_label(g.group_type) {
                        let id = g.label_u32();
                        let from = heads.ids[((id >> 24) as usize).min(heads.ids.len() - 1)] as usize;
                        g.label = numbers.of(from, id & 0x00FF_FFFF).to_le_bytes();
                        if owner_label(g.group_type) {
                            let key = (from as u64) << 24 | u64::from(id & 0x00FF_FFFF);
                            if let std::collections::hash_map::Entry::Vacant(e) = owners.entry(key) {
                                e.insert(self.owner(key, plan, numbers)?);
                            }
                            owner = owners.get(&key).cloned();
                        }
                    }
                    chain.push((g, owner));
                    at = *above;
                }
                chain.reverse();
                insert(&mut root, &chain, self.composed(r.key, &self.recs[&r.key], plan.recs.get(&r.key), numbers)?);
            }
        }
        Ok((root, kept))
    }

    /// The patch: for the records these two both change, or for all; new, or added to `target`.
    pub fn write(&self, plan: &Plan, only: Option<(usize, usize)>, target: Option<&Target>, about: &str) -> Result<Written, String> {
        let aimed = target.map(|t| self.aim(t)).transpose()?;
        // Once to see which masters it needs, and once with their numbers.
        let first = Numbers { used: RefCell::new(BTreeSet::from([0])), given: None };
        self.pass(plan, only, aimed.as_ref(), &first, &mut HashMap::new())?;
        // A plugin's own number, for one that is written into, is after its masters'.
        let own = self.names.len();
        let used: Vec<usize> = first.used.into_inner().into_iter().filter(|&i| i != own).collect();
        if let Some(&i) = used.iter().find(|&&i| i >= self.list.len()) {
            return Err(format!("It needs {}, which isn't on.", self.names[i]));
        }
        if used.len() > MOST {
            return Err(format!("It would need {} other plugins, and {MOST} is the most.", used.len()));
        }
        let mut given = vec![None; own + 1];
        used.iter().enumerate().for_each(|(n, &i)| given[i] = Some(n as u32));
        given[own] = Some(used.len() as u32);
        let second = Numbers { used: RefCell::default(), given: Some(given) };
        let (mut root, kept) = self.pass(plan, only, aimed.as_ref(), &second, &mut HashMap::new())?;
        in_order(&mut root);
        let first = self.heads.first().and_then(Option::as_ref);
        let tops: Vec<[u8; 4]> = first.iter().flat_map(|h| &h.groups).filter(|(_, above)| above.is_none()).map(|(h, _)| group_of(h).label).collect();
        root.sort_by_key(|n| if let Node::Group(g) = n { tops.iter().position(|t| *t == g.header.label).unwrap_or(usize::MAX) } else { 0 });

        let names: Vec<String> = used.iter().map(|&i| self.file(i)).collect();
        let mut subs = vec![sub(b"HEDR", [1.34f32.to_le_bytes(), (count(&root) as u32).to_le_bytes(), 0x800u32.to_le_bytes()].concat())];
        let mut header = RecordHeader { sig: *b"TES4", data_size: 0, flags: 0, form_id: 0, vc_info: 0, form_version: 15, vc_info2: 0 };
        if let Some(a) = &aimed {
            header = a.header.clone();
            subs = a.head.iter().filter(|s| !matches!(&s.sig, b"MAST" | b"DATA" | b"ONAM")).cloned().collect();
            if let Some(h) = subs.iter_mut().find(|s| &s.sig == b"HEDR").filter(|s| s.data.len() >= 8) {
                h.data[4..8].copy_from_slice(&(count(&root) as u32).to_le_bytes());
            }
        } else {
            subs.push(sub(b"CNAM", zero_ended("xPatch")));
            subs.push(sub(b"SNAM", zero_ended(about)));
        }
        for name in &names {
            subs.push(sub(b"MAST", zero_ended(name)));
            subs.push(sub(b"DATA", vec![0; 8]));
        }
        let mut all = vec![Node::Record(made_record(header, &subs))];
        all.append(&mut root);
        let mut bytes = Vec::new();
        write_nodes(&all, &mut bytes);

        // Read back, as the game will.
        let plugin = fnv_esm::Plugin::parse(&bytes, String::new()).map_err(|e| format!("The patch didn't read back, so nothing was written: {e}"))?;
        let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
        let mut records = BTreeMap::new();
        let mut found = 0;
        let mut bad = None;
        let mine: HashSet<Key> = plan.recs.keys().filter(|k| self.of_pair(**k, only) && !aimed.as_ref().is_some_and(|a| a.theirs.contains(k))).copied().collect();
        fnv_esm::raw::visit_records(&plugin.nodes[1..], &mut |r, _| {
            let id = r.header.form_id;
            let Some(from) = lower.get((id >> 24) as usize) else { return };
            let at = used[(id >> 24) as usize] as u64;
            if mine.contains(&(at << 24 | u64::from(id & 0x00FF_FFFF))) {
                found += 1;
                match print_of(r, &lower, "") {
                    Some(print) => drop(records.insert(place_name(from, id & 0x00FF_FFFF), print)),
                    None => bad = Some(id),
                }
            }
        });
        if found != mine.len() || bad.is_some() {
            return Err(format!("The patch didn't read back the same, so nothing was written. {found} of {} records were there.", mine.len()));
        }
        Ok(Written { bytes, masters: names, records, kept })
    }

    /// Reads the plugin that is written into: what of it is the player's, and what was from here.
    fn aim(&self, target: &Target) -> Result<Aimed, String> {
        let plugin = fnv_esm::Plugin::parse(target.bytes, String::new()).map_err(|e| format!("That patch can't be read: {e}"))?;
        let head = plugin.header_record();
        let subs = head.subrecords().map_err(|e| e.to_string())?;
        let names = masters_of(&write_subrecords(&subs));
        let mut ids: Vec<usize> = Vec::new();
        for name in &names {
            ids.push(self.list.iter().position(|s| s.name == *name).ok_or_else(|| format!("That patch needs {name}, which isn't on or is below it."))?);
        }
        ids.push(self.names.len());
        let mut out = Aimed { header: head.header.clone(), head: subs, nodes: plugin.nodes[1..].to_vec(), ids, theirs: HashSet::new(), ours: HashSet::new(), stayed: RefCell::default() };
        let made = target.made.map(|m| &m.records);
        fnv_esm::raw::visit_records(&plugin.nodes[1..], &mut |r, _| {
            let id = r.header.form_id;
            let Some(name) = names.get((id >> 24) as usize) else { return };
            let key = (out.ids[(id >> 24) as usize] as u64) << 24 | u64::from(id & 0x00FF_FFFF);
            let was = made.and_then(|m| m.get(&place_name(name, id & 0x00FF_FFFF)));
            if was.is_some() && was == print_of(r, &names, "").as_ref() {
                out.ours.insert(id);
            } else {
                out.theirs.insert(key);
            }
        });
        Ok(out)
    }
}

/// A plugin that is written into, read.
struct Aimed {
    header: RecordHeader,
    head: Vec<Subrecord>,
    nodes: Vec<Node>,
    /// The number of each of its masters here, then its own.
    ids: Vec<usize>,
    /// Records that are the player's.
    theirs: HashSet<Key>,
    /// Records from here, by their FormIDs in the file: they are made anew.
    ours: HashSet<u32>,
    /// Those of them that stayed because others are in them.
    stayed: RefCell<BTreeSet<Key>>,
}

impl Aimed {
    fn carried(&self, numbers: &Numbers) -> Result<Vec<Node>, String> {
        self.nodes_of(&self.nodes, numbers)
    }

    fn id(&self, id: u32, numbers: &Numbers) -> u32 {
        if id == 0 { 0 } else { numbers.of(self.ids[((id >> 24) as usize).min(self.ids.len() - 1)], id & 0x00FF_FFFF) }
    }

    fn nodes_of(&self, nodes: &[Node], numbers: &Numbers) -> Result<Vec<Node>, String> {
        let mut out: Vec<Node> = Vec::new();
        for (i, node) in nodes.iter().enumerate() {
            match node {
                Node::Record(r) => {
                    // One that others are in stays for them.
                    let holds = matches!(nodes.get(i + 1), Some(Node::Group(g)) if form_label(g.header.group_type) && g.header.label_u32() == r.header.form_id);
                    if self.ours.contains(&r.header.form_id) {
                        if !holds {
                            continue;
                        }
                        let id = r.header.form_id;
                        self.stayed.borrow_mut().insert((self.ids[((id >> 24) as usize).min(self.ids.len() - 1)] as u64) << 24 | u64::from(id & 0x00FF_FFFF));
                    }
                    let subs = r.subrecords().map_err(|e| e.to_string())?;
                    let mut fresh = Vec::with_capacity(subs.len());
                    for at in 0..subs.len() {
                        fresh.push(Subrecord { data: masters::carried(r, &subs, at, self.ids.len() - 1, &|id| self.id(id, numbers))?, ..subs[at].clone() });
                    }
                    out.push(Node::Record(made_record(RecordHeader { form_id: self.id(r.header.form_id, numbers), ..r.header.clone() }, &fresh)));
                }
                Node::Group(g) => {
                    let mut header = g.header.clone();
                    if form_label(header.group_type) {
                        header.label = self.id(header.label_u32(), numbers).to_le_bytes();
                    }
                    let children = self.nodes_of(&g.children, numbers)?;
                    if !children.is_empty() {
                        out.push(Node::Group(Group { header, children, offset: 0 }));
                    }
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
#[path = "xpatch_tests.rs"]
mod tests;
