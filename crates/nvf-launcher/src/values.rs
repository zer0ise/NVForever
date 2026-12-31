//! What two plugins that change the same record do to each other, value by value. Each value is
//! held against the record as its maker has it: a plugin copies a whole record to change one
//! thing in it, so a value it left as it was is no choice of its own, but it still puts the
//! original back over what a plugin above it had changed.

use crate::masters;
use crate::plugin_facts::masters as masters_of;
use crate::sorter::Cost;
use fnv_esm::raw::{record_flags, Record, RecordHeader};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// A plugin that is on, in the load order.
#[derive(Clone, Debug)]
pub struct Source {
    /// In lower case.
    pub name: String,
    pub path: PathBuf,
    /// The game's own: its records are the original, not a change.
    pub own: bool,
    /// Held at the end of the list by the player: what it has is what the game uses.
    pub last: bool,
}

/// Each two plugins that differ somewhere, by their places in the list, the upper one first.
pub type Costs = BTreeMap<(usize, usize), Cost>;

/// A record across the plugins: its maker's number and its own there.
pub(crate) type Key = u64;
/// A record's values, each as a number for what it holds.
type Values = BTreeMap<[u8; 4], u64>;

/// Kinds that are used whole or put together by the game: land, paths, and their list.
fn whole(kind: &[u8; 4]) -> bool {
    matches!(kind, b"LAND" | b"NAVM" | b"NAVI" | b"TES4" | b"GRUP")
}

/// The value a field counts to. None for what follows from another one or is only a table: the
/// hashes of a model's textures, its bounds, a world's index. A script is one value, and so is a face.
fn value_of(sig: &[u8; 4]) -> Option<[u8; 4]> {
    Some(match sig {
        b"OFST" | b"MODT" | b"MO2T" | b"MO3T" | b"MO4T" | b"DMDT" | b"OBND" | b"RCLR" | b"EDID" => return None,
        b"SCDA" | b"SCTX" | b"SLSD" | b"SCVR" | b"SCRO" | b"SCRV" => *b"SCHR",
        b"FGGA" | b"FGTS" => *b"FGGS",
        other => *other,
    })
}

/// Fields that are a list, one entry in each, whose order means nothing to the game.
fn loose_list(kind: &[u8; 4], sig: &[u8; 4]) -> bool {
    matches!((kind, sig), (b"LVLI" | b"LVLN" | b"LVLC", b"LVLO") | (b"CONT" | b"NPC_" | b"CREA", b"CNTO") | (b"NPC_" | b"CREA", b"SNAM" | b"SPLO"))
}

pub(crate) struct Head {
    pub key: Key,
    pub head: RecordHeader,
    /// Where its data is in the file.
    pub at: u64,
    /// Made by this plugin.
    pub made: bool,
    /// The group it is in, in [`Heads::groups`].
    pub group: Option<u32>,
}

pub(crate) struct Heads {
    /// Each master's number here, then the plugin's own.
    pub ids: Vec<u32>,
    pub records: Vec<Head>,
    /// Each group's heading, and the group it is in.
    pub groups: Vec<([u8; 24], Option<u32>)>,
}

pub(crate) fn number(h: &[u8; 24], at: usize) -> u32 {
    u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]])
}

/// Every record's heading but those of `skip`. None when the file is no plugin or ends in the middle of one.
pub(crate) fn heads(source: &Source, id_of: &dyn Fn(&str) -> u32, skip: &dyn Fn(&[u8; 4]) -> bool) -> Option<Heads> {
    let file = std::fs::File::open(&source.path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut file = BufReader::with_capacity(1 << 16, file);
    let mut h = [0u8; 24];
    file.read_exact(&mut h).ok()?;
    let size = number(&h, 4);
    if &h[..4] != b"TES4" || u64::from(size) > len {
        return None;
    }
    let mut data = vec![0; size as usize];
    file.read_exact(&mut data).ok()?;
    let mut ids: Vec<u32> = masters_of(&data).iter().map(|m| id_of(m)).collect();
    let count = ids.len();
    ids.push(id_of(&source.name));
    let mut out = Heads { ids, records: Vec::new(), groups: Vec::new() };
    let mut inside: Vec<(u64, u32)> = Vec::new();
    let mut at = 24 + u64::from(size);
    while at + 24 <= len {
        file.read_exact(&mut h).ok()?;
        at += 24;
        while inside.last().is_some_and(|(end, _)| at > *end) {
            inside.pop();
        }
        let above = inside.last().map(|(_, i)| *i);
        if &h[..4] == b"GRUP" {
            inside.push((at - 24 + u64::from(number(&h, 4)), out.groups.len() as u32));
            out.groups.push((h, above));
            continue;
        }
        let head = RecordHeader { sig: [h[0], h[1], h[2], h[3]], data_size: number(&h, 4), flags: number(&h, 8), form_id: number(&h, 12), vc_info: number(&h, 16), form_version: u16::from_le_bytes([h[20], h[21]]), vc_info2: u16::from_le_bytes([h[22], h[23]]) };
        let size = u64::from(head.data_size);
        if at + size > len {
            return None;
        }
        if !skip(&head.sig) {
            let from = ((head.form_id >> 24) as usize).min(count);
            out.records.push(Head { key: u64::from(out.ids[from]) << 24 | u64::from(head.form_id & 0x00FF_FFFF), at, made: from == count, group: above, head });
        }
        file.seek_relative(size as i64).ok()?;
        at += size;
    }
    Some(out)
}

pub(crate) fn hashed(value: &impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// A record's values, with every FormID as a number that is the same in every plugin.
fn values(record: &Record, ids: &[u32]) -> Option<Values> {
    let count = ids.len() - 1;
    let same = |id: u32| ids[((id >> 24) as usize).min(count)].rotate_right(8) ^ (id & 0x00FF_FFFF);
    let mut parts: BTreeMap<[u8; 4], Vec<Vec<u8>>> = BTreeMap::new();
    for (sig, mut data) in masters::plain(record, count, &same)? {
        let Some(name) = value_of(&sig) else { continue };
        match (&record.header.sig, &sig) {
            // The upper bits of a cell's flags are whatever was in memory.
            (b"CELL", b"XCLC") if data.len() > 8 => {
                data.truncate(9);
                data[8] &= 15;
            }
            (b"CELL", b"XCLR") => {
                let mut list: Vec<[u8; 4]> = data.as_chunks::<4>().0.to_vec();
                list.sort_unstable();
                data = list.concat();
            }
            _ => {}
        }
        parts.entry(name).or_default().push(data);
    }
    // Deleted, and switched off at the start.
    let off = record.header.flags & (record_flags::DELETED | 0x800);
    if off != 0 {
        parts.insert(*b"\0off", vec![off.to_le_bytes().to_vec()]);
    }
    Some(
        parts
            .into_iter()
            .map(|(sig, mut list)| {
                if loose_list(&record.header.sig, &sig) {
                    list.sort_unstable();
                }
                (sig, hashed(&list))
            })
            .collect(),
    )
}

/// Reads the `wanted` records of one plugin.
fn read(source: &Source, heads: &Heads, wanted: &HashSet<Key>) -> Vec<(Key, bool, Values)> {
    let mut out = Vec::new();
    records(source, heads, wanted, &mut |r, record| {
        if let Some(values) = values(&record, &heads.ids) {
            out.push((r.key, r.made, values));
        }
    });
    out
}

/// Gives each of the `wanted` records of one plugin to `f`, with its data.
pub(crate) fn records(source: &Source, heads: &Heads, wanted: &HashSet<Key>, f: &mut dyn FnMut(&Head, Record)) {
    let Ok(file) = std::fs::File::open(&source.path) else { return };
    let mut file = BufReader::with_capacity(1 << 16, file);
    let mut at = 0u64;
    for r in heads.records.iter().filter(|r| wanted.contains(&r.key)) {
        let mut data = vec![0; r.head.data_size as usize];
        let there = i64::try_from(r.at - at).is_ok_and(|by| file.seek_relative(by).is_ok()) || file.seek(SeekFrom::Start(r.at)).is_ok();
        if !there || file.read_exact(&mut data).is_err() {
            return;
        }
        at = r.at + data.len() as u64;
        f(r, Record { header: r.head.clone(), raw: data.into(), offset: r.at });
    }
}

/// What the record's two changes come to, `a` over `b`, both held against the original.
fn weigh(original: &Values, a: &Values, b: &Values, cost: &mut Cost) {
    let names: HashSet<&[u8; 4]> = original.keys().chain(a.keys()).chain(b.keys()).collect();
    for name in names {
        let (o, a, b) = (original.get(name), a.get(name), b.get(name));
        match (a != o, b != o) {
            (true, false) => cost.above += 1,
            (false, true) => cost.below += 1,
            (true, true) if a != b => cost.both += 1,
            _ => {}
        }
    }
}

/// Runs `work` over 0..n on a few threads; the results are in order.
pub(crate) fn spread<T: Send>(n: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 6);
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let run = || {
            let mut out = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= n {
                    return out;
                }
                out.push((i, work(i)));
            }
        };
        let jobs: Vec<_> = (0..threads).map(|_| s.spawn(run)).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    });
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, t)| t).collect()
}

/// A number for each plugin: its place in `list`, or one after them for a master that isn't in it.
pub(crate) fn numbers(list: &[Source]) -> HashMap<String, u32> {
    let mut ids: HashMap<String, u32> = list.iter().enumerate().map(|(i, s)| (s.name.clone(), i as u32)).collect();
    // A master that is not in the list has a number of its own too.
    for s in list {
        if let fnv_install::plugins::Masters::Listed(names) = fnv_install::plugins::read_masters(&s.path) {
            for name in names {
                let next = ids.len() as u32;
                ids.entry(name.to_lowercase()).or_insert(next);
            }
        }
    }
    ids
}

fn work_out(list: &[Source]) -> Costs {
    let ids = numbers(list);
    let id_of = |name: &str| ids.get(name).copied().unwrap_or(u32::MAX);
    let all: Vec<Option<Heads>> = spread(list.len(), |i| heads(&list[i], &id_of, &whole));
    if all.iter().filter(|h| h.is_some()).count() < 2 {
        return Costs::new();
    }
    let (mut once, mut wanted) = (HashSet::new(), HashSet::new());
    for (_, heads) in list.iter().zip(&all).filter(|(s, _)| !s.own) {
        for r in heads.iter().flat_map(|h| &h.records).filter(|r| !r.made) {
            if !once.insert(r.key) {
                wanted.insert(r.key);
            }
        }
    }
    drop(once);
    let found = spread(list.len(), |i| all[i].as_ref().map(|h| read(&list[i], h, &wanted)).unwrap_or_default());
    let mut original: HashMap<Key, Values> = HashMap::new();
    let mut changes: HashMap<Key, Vec<(usize, Values)>> = HashMap::new();
    for (i, records) in found.into_iter().enumerate() {
        for (key, made, values) in records {
            // The game's own add-ons change its records too: the last of them is the original.
            if list[i].own || made { original.insert(key, values); } else { changes.entry(key).or_default().push((i, values)); }
        }
    }
    // A patch over two others: it needs both, or the player holds it at the end.
    let needs = |i: usize, other: usize| all[i].as_ref().is_some_and(|h| h.ids[..h.ids.len() - 1].contains(&(other as u32)));
    let mut out = Costs::new();
    for (key, who) in &changes {
        let Some(original) = original.get(key) else { continue };
        for (n, (a, va)) in who.iter().enumerate() {
            for (m, (b, vb)) in who.iter().enumerate().skip(n + 1).filter(|(_, (b, _))| b != a) {
                // What one below both has of this record counts, whichever way round they are.
                if who[m + 1..].iter().any(|(c, _)| (list[*c].last && !list[*b].last) || (needs(*c, *a) && needs(*c, *b))) {
                    continue;
                }
                weigh(original, va, vb, out.entry((*a, *b)).or_default());
            }
        }
    }
    out
}

/// The costs for `list`, kept while none of its files changes.
pub fn compare(list: &[Source]) -> Arc<Costs> {
    type Stamp = Vec<(PathBuf, u64, Option<SystemTime>, bool)>;
    static LAST: Mutex<Option<(Stamp, Arc<Costs>)>> = Mutex::new(None);
    let stamp: Stamp = list.iter().map(|s| std::fs::metadata(&s.path).map_or((s.path.clone(), 0, None, s.last), |m| (s.path.clone(), m.len(), m.modified().ok(), s.last))).collect();
    if let Ok(last) = LAST.lock() {
        if let Some((_, costs)) = last.as_ref().filter(|(was, _)| *was == stamp) {
            return costs.clone();
        }
    }
    let costs = Arc::new(work_out(list));
    if let Ok(mut last) = LAST.lock() {
        *last = Some((stamp, costs.clone()));
    }
    costs
}

#[cfg(test)]
mod tests {
    use super::*;
    use fnv_esm::raw::{write_subrecords, Subrecord};

    fn field(sig: &[u8; 4], data: &[u8]) -> Subrecord {
        Subrecord { sig: *sig, data: data.to_vec(), extended: false }
    }

    fn record(kind: &[u8; 4], id: u32, subs: &[Subrecord]) -> Vec<u8> {
        let data = write_subrecords(subs);
        let mut out = kind.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend([0; 4]);
        out.extend(id.to_le_bytes());
        out.extend([0; 8]);
        out.extend(data);
        out
    }

    fn list(tag: &str, files: &[(&str, &[&str], Vec<u8>)]) -> Vec<Source> {
        let dir = std::env::temp_dir().join(format!("nvf-values-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        files
            .iter()
            .map(|(name, masters, body)| {
                let subs: Vec<Subrecord> = masters.iter().map(|m| field(b"MAST", format!("{m}\0").as_bytes())).collect();
                let path = dir.join(name);
                std::fs::write(&path, [record(b"TES4", 0, &subs), body.clone()].concat()).unwrap();
                Source { name: name.to_lowercase(), path, own: *name == "FalloutNV.esm", last: false }
            })
            .collect()
    }

    fn weapon(id: u32, name: &str, script: u32) -> Vec<u8> {
        record(b"WEAP", id, &[field(b"FULL", format!("{name}\0").as_bytes()), field(b"SCRI", &script.to_le_bytes())])
    }

    #[test]
    fn a_value_left_as_it_was_costs_the_one_above_its_change() {
        let base: &[&str] = &["FalloutNV.esm"];
        let list = list("cost", &[
            ("FalloutNV.esm", &[], weapon(0x900, "Rifle", 0x901)),
            ("Names.esp", base, weapon(0x900, "Long rifle", 0x901)),
            ("Scripts.esp", base, weapon(0x900, "Rifle", 0x902)),
            ("Other names.esp", base, weapon(0x900, "Old rifle", 0x901)),
            ("Alone.esp", base, weapon(0x955, "Nothing", 1)),
        ]);
        let costs = compare(&list);
        assert_eq!(costs[&(1, 2)], Cost { above: 1, below: 1, both: 0 });
        assert_eq!(costs[&(1, 3)], Cost { above: 0, below: 0, both: 1 });
        assert_eq!(costs.len(), 3);
    }

    #[test]
    fn the_same_link_is_the_same_value_whatever_its_number_is() {
        // Both point the rifle at the script of Lib.esm, which is another master in each.
        let list = list("links", &[
            ("FalloutNV.esm", &[], weapon(0x900, "Rifle", 0x901)),
            ("Lib.esm", &["FalloutNV.esm"], record(b"SCPT", 0x0100_0A00, &[])),
            ("Pad.esm", &["FalloutNV.esm"], Vec::new()),
            ("A.esp", &["FalloutNV.esm", "Lib.esm"], weapon(0x900, "Rifle", 0x0100_0A00)),
            ("B.esp", &["FalloutNV.esm", "Pad.esm", "Lib.esm"], weapon(0x900, "Rifle", 0x0200_0A00)),
            ("C.esp", &["FalloutNV.esm", "Pad.esm", "Lib.esm"], weapon(0x900, "Rifle", 0x0100_0A00)),
        ]);
        let costs = compare(&list);
        assert!(costs[&(3, 4)].harmless());
        assert_eq!(costs[&(3, 5)], Cost { above: 0, below: 0, both: 1 });
    }

    #[test]
    fn what_a_patch_below_both_settles_is_no_loss() {
        let base: &[&str] = &["FalloutNV.esm"];
        let mut list = list("patch", &[
            ("FalloutNV.esm", &[], [weapon(0x900, "Rifle", 0x901), weapon(0x910, "Pistol", 0x901)].concat()),
            ("Names.esp", base, [weapon(0x900, "Long rifle", 0x901), weapon(0x910, "Old pistol", 0x901)].concat()),
            ("Scripts.esp", base, [weapon(0x900, "Rifle", 0x902), weapon(0x910, "Pistol", 0x902)].concat()),
            ("Patch.esp", &["FalloutNV.esm", "Names.esp", "Scripts.esp"], weapon(0x900, "Long rifle", 0x902)),
        ]);
        // The pistol is still between the two of them.
        assert_eq!(compare(&list)[&(1, 2)], Cost { above: 1, below: 1, both: 0 });
        // A patch that needs neither counts when the player holds it at the end.
        std::fs::write(&list[3].path, [record(b"TES4", 0, &[field(b"MAST", b"FalloutNV.esm\0")]), weapon(0x900, "Long rifle", 0x902)].concat()).unwrap();
        assert_eq!(compare(&list)[&(1, 2)], Cost { above: 2, below: 2, both: 0 });
        list[3].last = true;
        assert_eq!(compare(&list)[&(1, 2)], Cost { above: 1, below: 1, both: 0 });
        assert_eq!(compare(&list)[&(1, 3)], Cost { above: 0, below: 1, both: 0 });
    }

    /// Times it on a real list, whose plugins' paths are in the file `NVF_VALUES_LIST` names, a line each.
    #[test]
    #[ignore = "needs a real list"]
    fn on_a_real_list() {
        let text = std::fs::read_to_string(std::env::var("NVF_VALUES_LIST").unwrap()).unwrap();
        let list: Vec<Source> = text.lines().map(PathBuf::from).map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
            Source { own: fnv_install::plugins::is_base_game_plugin(&name), last: false, name, path }
        }).collect();
        let t = std::time::Instant::now();
        let costs = compare(&list);
        println!("{} plugins, {} pairs, {:?}", list.len(), costs.len(), t.elapsed());
        let mut all: Vec<_> = costs.iter().filter(|(_, c)| !c.harmless()).collect();
        all.sort_by_key(|(_, c)| std::cmp::Reverse(c.above + c.below + c.both));
        for ((a, b), c) in all {
            println!("{}\t{}\t{}\t{}\t{}", c.above, c.below, c.both, list[*a].name, list[*b].name);
        }
    }
}
