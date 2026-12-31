//! xFix: takes masters out of a plugin. A master that nothing in the plugin points at comes off
//! the list and the FormIDs are numbered again. One that is gone takes what is its own along: the
//! records that change it, the things placed from it, and its entries in lists. A single link to it
//! that stands in a field of its own is emptied, and those are listed, as only the player can say what belongs there.
//!
//! Where a record holds FormIDs is read from the project's own layouts (`schemas/fnv`). What can't
//! be read stops the whole thing: a plugin is never written with a number in it that was missed.

use fnv_esm::decode::{decode_sub, decode_type, DecodeCtx, SubStatus};
use fnv_esm::encode::{encode_sub, encode_type_mapped};
use fnv_esm::raw::{group_type, record_flags, write_nodes, write_subrecords, Group, Node, Record, RecordHeader, Subrecord};
use fnv_esm::schema::TypeDef;
use fnv_esm::{Plugin, Schema};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

const LAYOUTS: &[(&str, &str)] = &[
    ("ai", include_str!("../../../schemas/fnv/ai.json")),
    ("audio", include_str!("../../../schemas/fnv/audio.json")),
    ("combat", include_str!("../../../schemas/fnv/combat.json")),
    ("common", include_str!("../../../schemas/fnv/common.json")),
    ("effects", include_str!("../../../schemas/fnv/effects.json")),
    ("gameplay", include_str!("../../../schemas/fnv/gameplay.json")),
    ("objects", include_str!("../../../schemas/fnv/objects.json")),
    ("placed", include_str!("../../../schemas/fnv/placed.json")),
    ("sky", include_str!("../../../schemas/fnv/sky.json")),
    ("world", include_str!("../../../schemas/fnv/world.json")),
];

fn schema() -> Result<&'static Schema, String> {
    static ONE: OnceLock<Result<Schema, String>> = OnceLock::new();
    ONE.get_or_init(|| {
        let mut s = Schema::default();
        for (name, text) in LAYOUTS {
            s.merge_str(text, name).map_err(|e| e.to_string())?;
        }
        s.validate().map_err(|e| e.to_string())?;
        Ok(s)
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// A master of a plugin, and what in the plugin is about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Master {
    pub name: String,
    /// Records of its own that the plugin changes.
    pub changed: usize,
    /// Links to it in the plugin's other records.
    pub links: usize,
}

/// One thing done to a record.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Done {
    /// Its type and name, or its number without one.
    pub record: String,
    /// The field's name.
    pub field: String,
}

#[derive(Debug, Default)]
pub struct Fixed {
    pub bytes: Vec<u8>,
    /// The masters that are left.
    pub masters: Vec<String>,
    /// Records that went.
    pub records: Vec<Done>,
    /// Entries that went out of lists.
    pub entries: Vec<Done>,
    /// Links that are empty now.
    pub emptied: Vec<Done>,
}

const PLACED: &[&[u8; 4]] = &[b"REFR", b"ACHR", b"ACRE", b"PGRE", b"PMIS", b"PBEA", b"PFLA", b"PCBE"];

/// Fields that stand in a record once for each entry of a list, and those that belong to the entry
/// and follow it.
fn entry(record: &[u8; 4], sub: &[u8; 4]) -> Option<&'static [&'static [u8; 4]]> {
    Some(match (record, sub) {
        (b"CONT" | b"NPC_" | b"CREA", b"CNTO") | (b"LVLI" | b"LVLN" | b"LVLC", b"LVLO") => &[b"COED"],
        (b"FLST", b"LNAM") | (b"NPC_" | b"CREA", b"SNAM" | b"SPLO" | b"PKID") | (b"RACE", b"SPLO") | (b"FACT", b"XNAM") => &[],
        (b"DIAL", b"QSTI" | b"QSTR") => &[b"INFC", b"INFX"],
        (b"INFO", b"NAME" | b"TCLT" | b"TCLF" | b"TCFU") | (b"REFR", b"XAPR" | b"XPWR" | b"XLTW") => &[],
        (b"NAVI", b"NVMI" | b"NVCI") => &[],
        (b"RCPE", b"RCIL" | b"RCOD") => &[b"RCQY"],
        (b"ALCH" | b"ENCH" | b"SPEL" | b"INGR", b"EFID") => &[b"EFIT", b"CTDA"],
        (b"QUST", b"QSTA") => &[b"CTDA"],
        _ => return None,
    })
}

/// What of a group's label is a FormID.
fn names_a_record(kind: i32) -> bool {
    matches!(kind, group_type::WORLD_CHILDREN | group_type::CELL_CHILDREN | group_type::TOPIC_CHILDREN | group_type::CELL_PERSISTENT_CHILDREN | group_type::CELL_TEMPORARY_CHILDREN | group_type::CELL_VISIBLE_DISTANT_CHILDREN)
}

fn word(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Where a field has a number that is a FormID only in some cases, which the layouts give as a
/// plain number: the offsets that hold one here [documented: xEdit wbDefinitionsFNV.pas, its unions
/// named in `schemas/fnv`]. `masters`: how many the plugin has.
fn sometimes(record: &[u8; 4], s: &Subrecord, ty: &TypeDef, kind: Option<u8>, masters: usize) -> Vec<usize> {
    let d = &s.data;
    // A number that a FormID could be. The first master's stay as they are whatever they mean, and
    // no count or rank is as big as the others' are. A round number in floating point is told by its low half.
    let form = |at: usize| word(d, at).is_some_and(|v| v & 0x00FF_FFFF >= 0x800 && (v >> 24) as usize <= masters && !(v >> 24 >= 0x3D && v & 0xFFFF == 0));
    let named = if let TypeDef::Named(n) = ty { n.as_str() } else { "" };
    let list: &[usize] = match (record, &s.sig, named) {
        // Compared with a global (0x04), its two parameters, and what it runs on.
        (_, _, "Condition") => {
            let mut out: Vec<usize> = [12, 16].into_iter().filter(|&at| form(at)).collect();
            if d.first().is_some_and(|t| t & 4 != 0) {
                out.push(4);
            }
            if word(d, 20) == Some(2) {
                out.push(24);
            }
            return out;
        }
        (_, _, "PackageLocation") if matches!(word(d, 0), Some(0 | 1 | 4)) => &[4],
        (_, _, "PackageTarget") if matches!(word(d, 0), Some(0 | 1)) => &[4],
        // The global of an owner that is a person; a faction's is a rank.
        (_, b"COED", _) if form(4) => &[4],
        // A voice note's topic; a text note's text.
        (b"NOTE", b"TNAM", _) if kind == Some(3) && d.len() == 4 => &[0],
        _ => &[],
    };
    list.to_vec()
}

/// Where the FormIDs are in fields that the layouts don't have [documented: xEdit
/// wbDefinitionsFNV.pas, records NAVI, NAVM, RCPE, PERK, RGDL and CREA; checked on the add-ons' own files].
fn by_hand(record: &[u8; 4], s: &Subrecord, kind: Option<u8>) -> Option<Vec<usize>> {
    let n = s.data.len();
    Some(match (record, &s.sig) {
        // Hashes of texture names, the bones of a ragdoll, and a navmesh's points, triangles,
        // cover and grid.
        (_, b"NIFT") | (b"RGDL", b"RAFB" | b"RAPS") | (b"NAVM", b"NVVX" | b"NVTR" | b"NVCA" | b"NVGD") => Vec::new(),
        (b"RCPE", b"RCIL" | b"RCOD") if n == 4 => vec![0],
        // The perk's own, then a quest and its stage, an ability, or where the effect goes in.
        (b"PERK", b"DATA") => match (kind, n) {
            (None, _) | (Some(2), _) => Vec::new(),
            (Some(0), 4..) | (Some(1), 4) => vec![0],
            _ => return None,
        },
        // A levelled list, or numbers.
        (b"PERK", b"EPFD") => match (kind, n) {
            (Some(3), 4) => vec![0],
            (Some(3) | None, _) => return None,
            _ => Vec::new(),
        },
        // The cell it is in, then how many points, triangles, edges, cover and doors it has.
        (b"NAVM", b"DATA") if n == 20 || n == 24 => vec![0],
        // The skill and its level, then the two categories.
        (b"RCPE", b"DATA") if n == 16 => vec![8, 12],
        // Flags, the navmesh, and the cell or world it is in.
        (b"NAVI", b"NVMI") if n >= 12 => vec![4, 8],
        // The navmesh, then three lists with their counts.
        (b"NAVI", b"NVCI") => {
            let mut at = 4;
            let mut out = vec![0];
            for _ in 0..3 {
                let count = word(&s.data, at)? as usize;
                at += 4;
                if count > n / 4 {
                    return None;
                }
                out.extend((0..count).map(|i| at + 4 * i));
                at += 4 * count;
            }
            if at != n {
                return None;
            }
            out
        }
        // A door and its triangle; a kind, the other navmesh and its triangle.
        (b"NAVM", b"NVDP") if n.is_multiple_of(8) => (0..n).step_by(8).collect(),
        (b"NAVM", b"NVEX") if n.is_multiple_of(10) => (4..n).step_by(10).collect(),
        _ => return None,
    })
}

/// A field of [`by_hand`] without its dead elements, and how many those were. None when the field
/// has no list that can be cut.
fn thinned_by_hand(record: &[u8; 4], s: &Subrecord, dead: &dyn Fn(u32) -> bool) -> Option<(Vec<u8>, usize)> {
    let d = &s.data;
    let is_dead = |at: usize| word(d, at).is_some_and(dead);
    let (mut out, mut gone) = (Vec::with_capacity(d.len()), 0);
    match (record, &s.sig) {
        (b"NAVM", b"NVDP") => {
            for part in d.as_chunks::<8>().0 {
                if word(part, 0).is_some_and(dead) { gone += 1 } else { out.extend_from_slice(part) }
            }
        }
        (b"NAVI", b"NVCI") if !is_dead(0) => {
            out.extend_from_slice(&d[..4]);
            let mut at = 4;
            for _ in 0..3 {
                let count = word(d, at)? as usize;
                let left: Vec<u32> = (0..count).filter_map(|i| word(d, at + 4 + 4 * i)).filter(|&id| !dead(id)).collect();
                gone += count - left.len();
                out.extend((left.len() as u32).to_le_bytes());
                left.iter().for_each(|id| out.extend(id.to_le_bytes()));
                at += 4 + 4 * count;
            }
        }
        _ => return None,
    }
    Some((out, gone))
}

/// The FormIDs of `s`, zeros left out.
fn ids(record: &[u8; 4], s: &Subrecord, kind: Option<u8>, masters: usize) -> Result<Vec<u32>, String> {
    let schema = schema()?;
    if let Some(places) = by_hand(record, s, kind) {
        return Ok(places.into_iter().filter_map(|at| word(&s.data, at)).filter(|&id| id != 0).collect());
    }
    let mut out = Vec::new();
    let mut seen = |id: u32| {
        if id != 0 {
            out.push(id);
        }
    };
    let status = decode_sub(record, s, &mut DecodeCtx { schema, on_formid: Some(&mut seen) }).status;
    if status != SubStatus::Ok {
        // Nothing in it could be one that has to be written anew.
        let quiet = s.data.windows(4).all(|w| {
            let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
            v & 0x00FF_FFFF < 0x800 || v >> 24 == 0 || (v >> 24) as usize > masters
        });
        return if quiet { Ok(Vec::new()) } else { Err(format!("its {} field could not be read", String::from_utf8_lossy(&s.sig))) };
    }
    if let Some(def) = schema.lookup(record, &s.sig) {
        out.extend(sometimes(record, s, &def.ty, kind, masters).into_iter().filter_map(|at| word(&s.data, at)).filter(|&id| id != 0));
    }
    Ok(out)
}

/// `s` with each FormID as `map` gives it.
fn mapped(record: &[u8; 4], s: &Subrecord, kind: Option<u8>, masters: usize, map: &dyn Fn(u32) -> u32) -> Result<Vec<u8>, String> {
    let schema = schema()?;
    let to = |id: u32| if id == 0 { 0 } else { map(id) };
    if let Some(places) = by_hand(record, s, kind) {
        let mut out = s.data.clone();
        for at in places {
            if let Some(id) = word(&s.data, at) {
                out[at..at + 4].copy_from_slice(&to(id).to_le_bytes());
            }
        }
        return Ok(out);
    }
    let found = decode_sub(record, s, &mut DecodeCtx { schema, on_formid: None });
    let (Some(def), Some(value), SubStatus::Ok) = (schema.lookup(record, &s.sig), found.value, found.status) else { return Ok(s.data.clone()) };
    let unread = || format!("its {} field could not be written back", String::from_utf8_lossy(&s.sig));
    if encode_sub(record, &s.sig, &value, schema).ok().as_deref() != Some(&s.data[..]) {
        // Not to be written back exactly: fine when there is nothing in it to change.
        return if ids(record, s, kind, masters)?.iter().all(|&id| to(id) == id) { Ok(s.data.clone()) } else { Err(unread()) };
    }
    let mut out = Vec::with_capacity(s.data.len());
    encode_type_mapped(&def.ty, &value, schema, &mut out, &mut |id| to(id)).map_err(|_| unread())?;
    for at in sometimes(record, s, &def.ty, kind, masters) {
        if let (Some(id), Some(place)) = (word(&s.data, at), out.get_mut(at..at + 4)) {
            place.copy_from_slice(&to(id).to_le_bytes());
        }
    }
    Ok(out)
}

/// The fields of `r` with each FormID as `map` gives it, so records of two plugins can be held
/// against each other. One that can't be read is as it is. None when the record can't be read.
pub(crate) fn plain(r: &Record, masters: usize, map: &dyn Fn(u32) -> u32) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    let subs = r.subrecords().ok()?;
    let sig = r.header.sig;
    Some(subs.iter().enumerate().map(|(at, s)| (s.sig, mapped(&sig, s, kind_of(&sig, &subs, at), masters, map).unwrap_or_else(|_| s.data.clone()))).collect())
}

/// The field at `at` of `r`'s `subs` with each FormID as `map` gives it. An error when it holds
/// something that can't be read and could be one.
pub(crate) fn carried(r: &Record, subs: &[Subrecord], at: usize, masters: usize, map: &dyn Fn(u32) -> u32) -> Result<Vec<u8>, String> {
    let (sig, s) = (r.header.sig, &subs[at]);
    let kind = kind_of(&sig, subs, at);
    let said = |e: String| format!("{}: {e}", label(r, subs));
    ids(&sig, s, kind, masters).map_err(said)?;
    mapped(&sig, s, kind, masters, map).map_err(said)
}

/// A record's type and name, and a field's name, for the player.
pub(crate) fn record_name(r: &Record, subs: &[Subrecord]) -> String {
    label(r, subs)
}

pub(crate) fn field_name(record: &[u8; 4], sub: &[u8; 4]) -> String {
    field(record, sub)
}

/// Whether a field is numbers side by side, which can be told apart one by one.
pub(crate) fn is_numbers(record: &[u8; 4], sub: &[u8; 4]) -> bool {
    schema().ok().and_then(|s| s.lookup(record, sub).map(|d| matches!(s.resolve(&d.ty), TypeDef::Struct(_)))).unwrap_or(false)
}

/// What a field holds, by the layouts.
pub(crate) fn shown(record: &[u8; 4], s: &Subrecord) -> Option<serde_json::Value> {
    decode_sub(record, s, &mut DecodeCtx { schema: schema().ok()?, on_formid: None }).value
}

/// `s`, when all of it is a list in one field, without the elements that have a dead FormID.
fn thinned(record: &[u8; 4], s: &Subrecord, dead: &dyn Fn(u32) -> bool) -> Option<(Vec<u8>, usize)> {
    let schema = schema().ok()?;
    let TypeDef::Array { elem, count: None, prefix: None } = schema.resolve(&schema.lookup(record, &s.sig)?.ty) else { return None };
    let size = schema.fixed_size(elem).filter(|&n| n > 0 && s.data.len().is_multiple_of(n))?;
    let (mut out, mut gone) = (Vec::with_capacity(s.data.len()), 0);
    for part in s.data.chunks(size) {
        let mut bad = false;
        let mut seen = |id: u32| bad |= id != 0 && dead(id);
        decode_type(elem, &mut fnv_util::Cursor::new(part), &mut DecodeCtx { schema, on_formid: Some(&mut seen) }).ok()?;
        if bad { gone += 1 } else { out.extend_from_slice(part) }
    }
    Some((out, gone))
}

fn label(r: &Record, subs: &[Subrecord]) -> String {
    let name = subs.iter().find(|s| &s.sig == b"EDID").map(|s| String::from_utf8_lossy(s.data.strip_suffix(&[0]).unwrap_or(&s.data)).into_owned()).filter(|n| !n.is_empty());
    format!("{} {}", r.sig_str(), name.unwrap_or_else(|| format!("{:08X}", r.header.form_id)))
}

fn field(record: &[u8; 4], sub: &[u8; 4]) -> String {
    let name = schema().ok().and_then(|s| s.lookup(record, sub)).map(|d| d.name.clone()).filter(|n| !n.is_empty());
    name.unwrap_or_else(|| String::from_utf8_lossy(sub).into_owned())
}

/// What another field says about the one at `at`: a note's kind for its text, and for a perk's
/// effect its kind and that of its value.
fn kind_of(record: &[u8; 4], subs: &[Subrecord], at: usize) -> Option<u8> {
    let first = |s: &Subrecord| s.data.first().copied();
    let before = |sig: &[u8; 4]| subs[..at].iter().rev().find(|s| &s.sig == sig).and_then(first);
    match (record, &subs[at].sig) {
        (b"NOTE", b"TNAM") => subs.iter().find(|s| &s.sig == b"DATA").and_then(first),
        (b"PERK", b"DATA") => before(b"PRKE"),
        (b"PERK", b"EPFD") => before(b"EPFT"),
        _ => None,
    }
}

fn each<'a>(nodes: &'a [Node], f: &mut dyn FnMut(&'a Record) -> Result<(), String>) -> Result<(), String> {
    for node in nodes {
        match node {
            Node::Record(r) => f(r)?,
            Node::Group(g) => each(&g.children, f)?,
        }
    }
    Ok(())
}

fn read(bytes: &[u8]) -> Result<Plugin, String> {
    Plugin::parse(bytes, String::new()).map_err(|e| format!("This plugin can't be read: {e}"))
}

/// The plugin's masters, each with how much in the plugin is about it.
pub fn look(bytes: &[u8]) -> Result<Vec<Master>, String> {
    let plugin = read(bytes)?;
    let mut out: Vec<Master> = plugin.header.masters.iter().map(|m| Master { name: m.name.clone(), ..Master::default() }).collect();
    let count = out.len();
    each(&plugin.nodes[1..], &mut |r| {
        if let Some(m) = out.get_mut((r.header.form_id >> 24) as usize) {
            m.changed += 1;
        }
        let subs = r.subrecords().map_err(|e| format!("{:08X}: {e}", r.header.form_id))?;
        for (at, s) in subs.iter().enumerate() {
            for id in ids(&r.header.sig, s, kind_of(&r.header.sig, &subs, at), count).map_err(|e| format!("{}: {e}", label(r, &subs)))? {
                if let Some(m) = out.get_mut((id >> 24) as usize) {
                    m.links += 1;
                }
            }
        }
        Ok(())
    })?;
    Ok(out)
}

struct Work {
    masters: usize,
    /// The number each master gets, none for one that goes.
    keep: Vec<Option<u32>>,
    own: u32,
    /// Records that go because of what they are about: the plugin's own, and its changes to
    /// another's, which then is as that one has it.
    gone: HashSet<u32>,
    done: Fixed,
}

impl Work {
    fn dead(&self, id: u32) -> bool {
        id != 0 && (self.keep.get((id >> 24) as usize).is_some_and(Option::is_none) || ((id >> 24) as usize >= self.masters && self.gone.contains(&id)))
    }

    fn goes(&self, id: u32) -> bool {
        self.dead(id) || self.gone.contains(&id)
    }

    fn map(&self, id: u32) -> u32 {
        let low = id & 0x00FF_FFFF;
        match self.keep.get((id >> 24) as usize) {
            Some(Some(n)) => (n << 24) | low,
            Some(None) => 0,
            None => (self.own << 24) | low,
        }
    }

    /// Finds the plugin's own records that can't stay: placed from something that is gone, said in
    /// a quest that is gone, or in a cell or topic that is.
    fn find_gone(&mut self, nodes: &[Node], inside: bool) -> Result<(), String> {
        for node in nodes {
            match node {
                Node::Group(g) => self.find_gone(&g.children, inside || (names_a_record(g.header.group_type) && self.dead(g.header.label_u32())))?,
                Node::Record(r) => {
                    let id = r.header.form_id;
                    let key: Option<&[u8; 4]> = if PLACED.contains(&&r.header.sig) { Some(b"NAME") } else if &r.header.sig == b"INFO" { Some(b"QSTI") } else { None };
                    let mut lost = inside;
                    if let Some(key) = key.filter(|_| !lost) {
                        let subs = r.subrecords().map_err(|e| e.to_string())?;
                        lost = subs.iter().find(|s| s.sig == *key).and_then(|s| word(&s.data, 0)).is_some_and(|to| self.dead(to));
                    }
                    if lost {
                        self.gone.insert(id);
                    }
                }
            }
        }
        Ok(())
    }

    fn record(&mut self, r: &Record) -> Result<Record, String> {
        let subs = r.subrecords().map_err(|e| format!("{:08X}: {e}", r.header.form_id))?;
        let sig = r.header.sig;
        let name = label(r, &subs);
        let wrong = |e: String| format!("{name}: {e}");
        let mut out: Vec<Subrecord> = Vec::with_capacity(subs.len());
        let mut at = 0;
        while at < subs.len() {
            let s = &subs[at];
            let kind = kind_of(&sig, &subs, at);
            at += 1;
            let bad = ids(&sig, s, kind, self.masters).map_err(wrong)?.into_iter().any(|id| self.dead(id));
            let done = Done { record: name.clone(), field: field(&sig, &s.sig) };
            let mut s = s.clone();
            if let Some((data, n)) = bad.then(|| thinned_by_hand(&sig, &s, &|id| self.dead(id))).flatten() {
                self.done.entries.extend(std::iter::repeat_n(done, n));
                // How many doors stands in the navmesh's data, before them.
                if &s.sig == b"NVDP" {
                    if let Some(doors) = out.iter_mut().find(|d| &d.sig == b"DATA").and_then(|d| d.data.get_mut(20..24)) {
                        doors.copy_from_slice(&((data.len() / 8) as u32).to_le_bytes());
                    }
                }
                if data.is_empty() {
                    continue;
                }
                s.data = data;
            } else if bad {
                if let Some(follow) = entry(&sig, &s.sig) {
                    while subs.get(at).is_some_and(|n| follow.contains(&&n.sig)) {
                        at += 1;
                    }
                    self.done.entries.push(done);
                    continue;
                }
                if &s.sig == b"COED" {
                    self.done.emptied.push(done);
                    continue;
                }
                if let Some((data, n)) = thinned(&sig, &s, &|id| self.dead(id)) {
                    self.done.entries.extend(std::iter::repeat_n(done, n));
                    // The count of an idle marker's list stands before it.
                    if (&sig, &s.sig) == (b"IDLM", b"IDLA") {
                        if let Some(c) = out.iter_mut().find(|c| &c.sig == b"IDLC").and_then(|c| c.data.first_mut()) {
                            *c = u8::try_from(data.len() / 4).unwrap_or(u8::MAX);
                        }
                    }
                    if data.is_empty() {
                        continue;
                    }
                    s.data = data;
                } else {
                    self.done.emptied.push(done);
                }
            }
            let data = mapped(&sig, &s, kind, self.masters, &|id| if self.dead(id) { 0 } else { self.map(id) }).map_err(wrong)?;
            out.push(Subrecord { data, ..s });
        }
        let form_id = if &sig == b"TES4" { 0 } else { self.map(r.header.form_id) };
        if form_id == r.header.form_id && out == subs {
            return Ok(r.clone());
        }
        Ok(made(RecordHeader { form_id, flags: r.header.flags & !record_flags::COMPRESSED, ..r.header.clone() }, &out, r.offset))
    }

    fn nodes(&mut self, nodes: &[Node]) -> Result<Vec<Node>, String> {
        let mut out = Vec::with_capacity(nodes.len());
        for node in nodes {
            match node {
                Node::Record(r) if self.goes(r.header.form_id) => {
                    let subs = r.subrecords().unwrap_or_default();
                    self.done.records.push(Done { record: label(r, &subs), field: String::new() });
                }
                Node::Record(r) => out.push(Node::Record(self.record(r)?)),
                Node::Group(g) => {
                    let mut header = g.header.clone();
                    let named = names_a_record(header.group_type);
                    let children = self.nodes(&g.children)?;
                    // A group whose record is gone is empty by now, and so may others be.
                    if children.is_empty() && !g.children.is_empty() {
                        continue;
                    }
                    if named {
                        header.label = self.map(header.label_u32()).to_le_bytes();
                    }
                    out.push(Node::Group(Group { header, children, offset: g.offset }));
                }
            }
        }
        Ok(out)
    }
}

fn made(mut header: RecordHeader, subs: &[Subrecord], offset: u64) -> Record {
    let raw = write_subrecords(subs);
    header.data_size = raw.len() as u32;
    Record { header, raw: raw.into(), offset }
}

fn count(nodes: &[Node]) -> usize {
    nodes.iter().map(|n| if let Node::Group(g) = n { 1 + count(&g.children) } else { 1 }).sum()
}

/// A record by where it comes from: its master in small letters, empty for the plugin's own, and
/// its number there.
type Whose = (String, u32);

/// What stands in the plugin, by where it comes from and not by number: each record's master and
/// number, and the links in it. For telling two plugins with other lists of masters apart.
fn meaning(plugin: &Plugin) -> Result<Vec<(Whose, Vec<Whose>)>, String> {
    let names: Vec<String> = plugin.header.masters.iter().map(|m| m.name.to_lowercase()).collect();
    let who = |id: u32| (names.get((id >> 24) as usize).cloned().unwrap_or_default(), id & 0x00FF_FFFF);
    let mut out = Vec::new();
    each(&plugin.nodes[1..], &mut |r| {
        let subs = r.subrecords().map_err(|e| e.to_string())?;
        let mut links = Vec::new();
        for (at, s) in subs.iter().enumerate() {
            links.extend(ids(&r.header.sig, s, kind_of(&r.header.sig, &subs, at), names.len())?.into_iter().map(who));
        }
        out.push((who(r.header.form_id), links));
        Ok(())
    })?;
    Ok(out)
}

/// `bytes` without the masters at `drop`, by their places in the plugin's list.
pub fn fix(bytes: &[u8], drop: &[usize]) -> Result<Fixed, String> {
    let plugin = read(bytes)?;
    let masters = plugin.header.masters.len();
    let mut next = 0;
    let keep: Vec<Option<u32>> = (0..masters).map(|i| (!drop.contains(&i)).then(|| { next += 1; next - 1 })).collect();
    if keep.first().is_some_and(Option::is_none) {
        // Its records are everywhere, and numbers that mean something else can't be told from them.
        return Err(format!("{} is the first master, which has to stay.", plugin.header.masters[0].name));
    }
    let mut work = Work { masters, keep, own: next, gone: HashSet::new(), done: Fixed::default() };
    // What goes can take others along: a door in a cell that is gone, and what is linked to it.
    loop {
        let before = work.gone.len();
        work.find_gone(&plugin.nodes[1..], false)?;
        if work.gone.len() == before {
            break;
        }
    }
    let body = work.nodes(&plugin.nodes[1..])?;
    let head = plugin.header_record();
    let mut subs = Vec::new();
    let mut index = 0;
    let mut dropping = false;
    for mut s in head.subrecords().map_err(|e| e.to_string())? {
        match &s.sig {
            b"MAST" => {
                dropping = work.keep.get(index).is_some_and(Option::is_none);
                index += 1;
                if dropping {
                    continue;
                }
            }
            b"DATA" if std::mem::take(&mut dropping) => continue,
            b"HEDR" if s.data.len() >= 8 => s.data[4..8].copy_from_slice(&(count(&body) as u32).to_le_bytes()),
            b"ONAM" => {
                s.data = s.data.as_chunks::<4>().0.iter().filter_map(|c| word(c, 0)).filter(|&id| !work.dead(id)).flat_map(|id| work.map(id).to_le_bytes()).collect();
                if s.data.is_empty() {
                    continue;
                }
            }
            _ => {}
        }
        subs.push(s);
    }
    let mut all = vec![Node::Record(made(head.header.clone(), &subs, 0))];
    all.extend(body);
    let mut done = work.done;
    write_nodes(&all, &mut done.bytes);
    // Read back: the same records and the same links as before, but for what went.
    let after = read(&done.bytes)?;
    done.masters = after.header.masters.iter().map(|m| m.name.clone()).collect();
    let gone: HashSet<String> = drop.iter().filter_map(|&i| plugin.header.masters.get(i)).map(|m| m.name.to_lowercase()).collect();
    let lost: HashSet<u32> = work.gone.iter().filter(|id| (**id >> 24) as usize >= masters).map(|id| id & 0x00FF_FFFF).collect();
    let names: Vec<String> = plugin.header.masters.iter().map(|m| m.name.to_lowercase()).collect();
    let went: HashSet<(String, u32)> = work.gone.iter().map(|id| (names.get((id >> 24) as usize).cloned().unwrap_or_default(), id & 0x00FF_FFFF)).collect();
    let still = |(from, id): &(String, u32)| !gone.contains(from) && !(from.is_empty() && lost.contains(id));
    let tally = |list: Vec<(Whose, Vec<Whose>)>| {
        let mut out: BTreeMap<Whose, Vec<Whose>> = BTreeMap::new();
        list.into_iter().filter(|(it, _)| !gone.contains(&it.0) && !went.contains(it)).for_each(|(it, links)| out.entry(it).or_default().extend(links.into_iter().filter(still)));
        out
    };
    let (was, is) = (tally(meaning(&plugin)?), tally(meaning(&after)?));
    // An entry can hold a second, living link, which goes with it.
    let cut = !done.entries.is_empty() || !done.emptied.is_empty();
    let odd = was.iter().zip(&is).find(|((a, x), (b, y))| a != b || if cut { y.iter().any(|l| !x.contains(l)) } else { x != y });
    if odd.is_some() || was.len() != is.len() || after.nodes.len() != all.len() {
        let at = odd.map(|((k, _), _)| format!(" It went wrong at {:06X}.", k.1)).unwrap_or_default();
        return Err(format!("The fixed plugin didn't read back the same, so nothing was changed.{at}"));
    }
    for list in [&mut done.records, &mut done.entries, &mut done.emptied] {
        list.sort();
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(sig: &[u8; 4], data: impl AsRef<[u8]>) -> Subrecord {
        Subrecord { sig: *sig, data: data.as_ref().to_vec(), extended: false }
    }

    fn record(sig: &[u8; 4], id: u32, subs: &[Subrecord]) -> Node {
        Node::Record(made(RecordHeader { sig: *sig, data_size: 0, flags: 0, form_id: id, vc_info: 0, form_version: 15, vc_info2: 0 }, subs, 0))
    }

    fn group(kind: i32, label: [u8; 4], children: Vec<Node>) -> Node {
        Node::Group(Group { header: fnv_esm::GroupHeader { size: 0, label, group_type: kind, stamp: 0, unknown1: 0, version: 0, unknown2: 0 }, children, offset: 0 })
    }

    fn plugin(masters: &[&str], body: Vec<Node>) -> Vec<u8> {
        let mut subs = vec![sub(b"HEDR", [&1.34f32.to_le_bytes()[..], &9u32.to_le_bytes(), &0x900u32.to_le_bytes()].concat())];
        for m in masters {
            subs.push(sub(b"MAST", [m.as_bytes(), &[0]].concat()));
            subs.push(sub(b"DATA", [0; 8]));
        }
        let mut out = Vec::new();
        write_nodes(&std::iter::once(record(b"TES4", 0, &subs)).chain(body).collect::<Vec<_>>(), &mut out);
        out
    }

    fn id(v: u32) -> [u8; 4] {
        v.to_le_bytes()
    }

    fn edid(name: &str) -> Subrecord {
        sub(b"EDID", [name.as_bytes(), &[0]].concat())
    }

    fn records(bytes: &[u8]) -> Vec<(String, u32, Vec<Subrecord>)> {
        let p = read(bytes).unwrap();
        let mut out = Vec::new();
        each(&p.nodes[1..], &mut |r| {
            out.push((r.sig_str(), r.header.form_id, r.subrecords().unwrap()));
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn a_master_nothing_points_at_only_changes_the_numbers() {
        let body = vec![group(0, *b"FLST", vec![record(b"FLST", 0x0300_0801, &[edid("Mine"), sub(b"LNAM", id(0x0000_1234)), sub(b"LNAM", id(0x0200_0900)), sub(b"LNAM", id(0x0300_0801))])])];
        let bytes = plugin(&["Game.esm", "Dead.esm", "Live.esm"], body);
        let seen = look(&bytes).unwrap();
        assert_eq!(seen.iter().map(|m| (m.changed, m.links)).collect::<Vec<_>>(), [(0, 1), (0, 0), (0, 1)]);
        let done = fix(&bytes, &[1]).unwrap();
        assert_eq!(done.masters, ["Game.esm", "Live.esm"]);
        assert!(done.records.is_empty() && done.entries.is_empty() && done.emptied.is_empty());
        let all = records(&done.bytes);
        assert_eq!((all[0].1, all[0].2[2].data.clone(), all[0].2[3].data.clone()), (0x0200_0801, id(0x0100_0900).to_vec(), id(0x0200_0801).to_vec()));
        // The header counts the record and its group.
        assert_eq!(read(&done.bytes).unwrap().header.num_records, 2);
        assert!(fix(&bytes, &[0]).is_err(), "the first stays");
    }

    #[test]
    fn what_is_about_a_dead_master_goes_and_the_rest_stays() {
        let condition = |kind: u8, value: u32, one: u32| [&[kind, 0, 0, 0][..], &id(value), &id(72), &id(one), &id(0), &id(0), &id(0)].concat();
        let body = vec![
            group(0, *b"FLST", vec![record(b"FLST", 0x0100_0001, &[edid("Theirs")]), record(b"FLST", 0x0200_0801, &[edid("Mine"), sub(b"LNAM", id(0x0100_0900)), sub(b"LNAM", id(0x0000_0901))])]),
            group(0, *b"CONT", vec![record(b"CONT", 0x0200_0802, &[edid("Box"), sub(b"CNTO", [id(0x0100_0900), id(3)].concat()), sub(b"COED", [id(0x0000_0901), id(2), id(0)].concat()), sub(b"CNTO", [id(0x0000_0902), id(1)].concat())])]),
            group(0, *b"SPEL", vec![record(b"SPEL", 0x0200_0803, &[edid("Kept"), sub(b"EFID", id(0x0000_0903)), sub(b"EFIT", [0; 20]), sub(b"CTDA", condition(0, 1.0f32.to_bits(), 0x0100_0904)), sub(b"CTDA", condition(4, 0x0200_0801, 0x0000_0905))])]),
            group(
                0,
                *b"CELL",
                vec![
                    record(b"CELL", 0x0200_0810, &[edid("Room")]),
                    group(group_type::CELL_CHILDREN, id(0x0200_0810), vec![group(group_type::CELL_TEMPORARY_CHILDREN, id(0x0200_0810), vec![record(b"REFR", 0x0200_0811, &[sub(b"NAME", id(0x0100_0900))]), record(b"REFR", 0x0000_0814, &[sub(b"NAME", id(0x0100_0900))]), record(b"REFR", 0x0200_0812, &[sub(b"NAME", id(0x0000_0906)), sub(b"XLKR", id(0x0200_0811)), sub(b"XESP", [id(0x0000_0814), id(0)].concat())])])]),
                    record(b"CELL", 0x0100_0020, &[edid("TheirRoom")]),
                    group(group_type::CELL_CHILDREN, id(0x0100_0020), vec![group(group_type::CELL_TEMPORARY_CHILDREN, id(0x0100_0020), vec![record(b"REFR", 0x0200_0813, &[sub(b"NAME", id(0x0000_0906))])])]),
                ],
            ),
        ];
        let bytes = plugin(&["Game.esm", "Dead.esm"], body);
        let done = fix(&bytes, &[1]).unwrap();
        let all = records(&done.bytes);
        assert_eq!(all.iter().map(|r| r.1).collect::<Vec<_>>(), [0x0100_0801, 0x0100_0802, 0x0100_0803, 0x0100_0810, 0x0100_0812]);
        assert_eq!(all[0].2.len(), 2, "one entry of the list went");
        assert_eq!(all[1].2.iter().map(|s| s.sig).collect::<Vec<_>>(), [*b"EDID", *b"CNTO"], "with what belongs to it");
        let conditions: Vec<_> = all[2].2.iter().filter(|s| &s.sig == b"CTDA").map(|s| (word(&s.data, 4), word(&s.data, 12))).collect();
        assert_eq!(conditions, [(Some(1.0f32.to_bits()), Some(0)), (Some(0x0100_0801), Some(0x0000_0905))], "a number to compare with is no link, a global is");
        assert_eq!(all[4].2[1].data, id(0), "what was linked to is gone");
        assert_eq!(all[4].2[2].data[..4], id(0x0000_0814), "the game's own is still there without the change to it");
        assert_eq!(done.records.len(), 5);
        assert_eq!((done.entries.len(), done.emptied.len()), (2, 2));
        assert_eq!(done.emptied[1].record, "SPEL Kept");
        // Nothing is left to do.
        assert_eq!(look(&done.bytes).unwrap().len(), 1);
    }

    #[test]
    fn a_navmesh_loses_only_its_links_to_what_is_gone() {
        let words = |list: &[u32]| list.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let edge = |to: u32| [&id(0)[..], &id(to), &7u16.to_le_bytes()].concat();
        let body = vec![
            group(0, *b"NAVI", vec![record(b"NAVI", 0x0001_4B92, &[
                sub(b"NVMI", words(&[0, 0x0200_0A00, 0x0000_0901, 0, 0, 0, 0, 0])),
                sub(b"NVMI", words(&[0, 0x0100_0A00, 0x0000_0901, 0, 0, 0, 0, 0])),
                sub(b"NVCI", words(&[0x0200_0A00, 2, 0x0100_0A00, 0x0000_0902, 0, 1, 0x0100_0A01])),
            ])]),
            group(0, *b"NAVM", vec![record(b"NAVM", 0x0200_0A00, &[sub(b"DATA", words(&[0x0200_0810, 9, 7, 2, 0, 2])), sub(b"NVDP", words(&[0x0100_0A01, 5, 0x0000_0903, 6])), sub(b"NVEX", [edge(0x0100_0A00), edge(0x0000_0904)].concat())])]),
        ];
        let done = fix(&plugin(&["Game.esm", "Dead.esm"], body), &[1]).unwrap();
        let all = records(&done.bytes);
        let data: Vec<_> = all.iter().flat_map(|r| &r.2).map(|s| s.data.clone()).collect();
        assert_eq!(data, [
            words(&[0, 0x0100_0A00, 0x0000_0901, 0, 0, 0, 0, 0]),
            words(&[0x0100_0A00, 1, 0x0000_0902, 0, 0]),
            words(&[0x0100_0810, 9, 7, 2, 0, 1]),
            words(&[0x0000_0903, 6]),
            [edge(0), edge(0x0000_0904)].concat(),
        ]);
        assert_eq!((done.entries.len(), done.emptied.len()), (4, 1));
    }

    #[test]
    fn what_can_not_be_read_stops_it() {
        let odd = |data: &[u8]| plugin(&["Game.esm", "Dead.esm", "Live.esm"], vec![group(0, *b"FLST", vec![record(b"FLST", 0x0300_0801, &[edid("Mine"), sub(b"ZZZZ", data)])])]);
        assert!(fix(&odd(&id(0x0200_0900)), &[1]).unwrap_err().contains("FLST Mine"));
        assert!(fix(&odd(b"plain text here"), &[1]).is_ok(), "nothing in it can be a number of a record");
    }

    /// Numbers of the plugin's own records that stand somewhere the reader doesn't say so: a field
    /// that the layouts have wrong would show up here again and again.
    #[test]
    #[ignore = "needs a folder of plugins in NVF_XFIX_PLUGINS (none are committed)"]
    fn no_field_holds_a_number_that_is_missed() {
        let root = std::path::PathBuf::from(std::env::var("NVF_XFIX_PLUGINS").unwrap());
        let mut missed: BTreeMap<String, (usize, HashSet<String>, String)> = BTreeMap::new();
        for (name, path) in fnv_install::plugins::plugins_in_tree(&root) {
            let plugin = read(&std::fs::read(&path).unwrap()).unwrap();
            let masters = plugin.header.masters.len();
            let mut own = HashSet::new();
            each(&plugin.nodes[1..], &mut |r| {
                own.insert(r.header.form_id);
                Ok(())
            })
            .unwrap();
            own.retain(|id| id >> 24 != 0 && id & 0x00FF_FFFF >= 0x800);
            each(&plugin.nodes[1..], &mut |r| {
                let subs = r.subrecords().unwrap();
                for (at, s) in subs.iter().enumerate() {
                    let Ok(found) = ids(&r.header.sig, s, kind_of(&r.header.sig, &subs, at), masters) else { continue };
                    for i in (0..s.data.len().saturating_sub(3)).step_by(2) {
                        let id = word(&s.data, i).unwrap();
                        if own.contains(&id) && !found.contains(&id) {
                            let m = missed.entry(format!("{} {} +{}", r.sig_str(), String::from_utf8_lossy(&s.sig), if s.data.len() > 64 { "many".into() } else { i.to_string() })).or_default();
                            m.0 += 1;
                            m.1.insert(name.clone());
                            m.2 = format!("{name} {:08X} {id:08X}", r.header.form_id);
                        }
                    }
                }
                Ok(())
            })
            .unwrap();
        }
        for (field, (n, plugins, one)) in missed {
            println!("MISSED {field}: {n} in {} plugins, such as {one}", plugins.len());
        }
    }

    /// Every plugin below NVF_XFIX_PLUGINS: read, and written with each master that nothing uses
    /// taken out, and with its last one gone.
    #[test]
    #[ignore = "needs a folder of plugins in NVF_XFIX_PLUGINS (none are committed)"]
    fn every_plugin_of_a_real_list() {
        let root = std::path::PathBuf::from(std::env::var("NVF_XFIX_PLUGINS").unwrap());
        let (mut n, mut unread, mut spare, mut bad) = (0, BTreeMap::<String, usize>::new(), 0, 0);
        for (name, path) in fnv_install::plugins::plugins_in_tree(&root) {
            let bytes = std::fs::read(&path).unwrap();
            n += 1;
            match look(&bytes) {
                Err(e) => {
                    println!("UNREAD {name}: {e}");
                    *unread.entry(e.split(": ").last().unwrap_or_default().to_string()).or_default() += 1;
                }
                Ok(list) => {
                    let idle: Vec<usize> = list.iter().enumerate().skip(1).filter(|(_, m)| m.changed + m.links == 0).map(|(i, _)| i).collect();
                    spare += idle.len();
                    for drop in [idle, vec![list.len().wrapping_sub(1)]] {
                        if drop.is_empty() || list.len() < 2 {
                            continue;
                        }
                        match fix(&bytes, &drop) {
                            Ok(d) => println!("ok {name} -{} of {}: {} records, {} entries, {} emptied", drop.len(), list.len(), d.records.len(), d.entries.len(), d.emptied.len()),
                            Err(e) => {
                                bad += 1;
                                println!("BAD {name}: {e}");
                            }
                        }
                    }
                }
            }
        }
        println!("{n} plugins, {spare} masters nothing uses, {bad} not fixed, unread {unread:?}");
    }
}
