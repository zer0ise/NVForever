//! What a plugin does, read from the headings of its records: whether it is about weather or
//! lighting, whether it is a patch, and which records of other plugins it changes. The records'
//! own data is skipped, so a big plugin takes a few milliseconds.

use std::collections::HashMap;
use std::io::{BufReader, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

#[derive(Debug, Default, PartialEq)]
pub struct Facts {
    /// In lower case.
    masters: Vec<String>,
    /// Weathers and climates.
    weather: usize,
    /// Lighting templates and image spaces.
    lighting: usize,
    /// Records of its own, and records it changes that another plugin made.
    own: usize,
    over: usize,
    /// Each record it changes, by the plugin that made it and its number. Sorted. Cells,
    /// worldspaces, land, paths and dialogue topics are left out: a plugin copies those to put
    /// something in them, and the game keeps what every plugin put there.
    pub changes: Vec<u64>,
}

/// From how many lighting records a plugin is one about lighting: a mod that adds a room or two
/// brings a few of its own.
const LIGHTING_FROM: usize = 10;

/// From how many changed records a plugin that adds little is one that fixes the game all over.
const FIXES_FROM: usize = 3000;

impl Facts {
    /// The tag for what it does, when its records tell.
    pub fn kind(&self) -> Option<&'static str> {
        if self.weather >= 3 && self.weather >= self.lighting {
            return Some("weather");
        }
        if self.lighting >= LIGHTING_FROM {
            return Some("lighting");
        }
        let of_a_mod = self.masters.iter().any(|m| !fnv_install::plugins::is_base_game_plugin(m));
        if !of_a_mod && self.changes.len() >= FIXES_FROM && self.over >= self.own * 4 {
            return Some("fixes");
        }
        // Needs a mod, and nearly all it does is change what is there.
        (of_a_mod && self.over > 0 && self.over >= self.own * 4).then_some("patch")
    }
}

/// How many of the same records two plugins change.
pub fn shared(a: &Facts, b: &Facts) -> usize {
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.changes.len() && j < b.changes.len() {
        match a.changes[i].cmp(&b.changes[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                (i, j, n) = (i + 1, j + 1, n + 1);
            }
        }
    }
    n
}

/// A record's place across plugins: a mark of its plugin's name over its number there.
fn place(plugin: &str, id: u32) -> u64 {
    let mark = plugin.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b.to_ascii_lowercase())).wrapping_mul(0x0100_0000_01b3));
    mark << 24 | u64::from(id & 0x00ff_ffff)
}

/// The masters a plugin's header record names, in lower case.
pub(crate) fn masters(header: &[u8]) -> Vec<String> {
    let (mut at, mut out) = (0, Vec::new());
    while let Some(head) = header.get(at..at + 6) {
        let size = usize::from(u16::from_le_bytes([head[4], head[5]]));
        let Some(data) = header.get(at + 6..at + 6 + size) else { break };
        if &head[..4] == b"MAST" {
            out.push(String::from_utf8_lossy(data).trim_end_matches('\0').to_lowercase());
        }
        at += 6 + size;
    }
    out
}

/// Reads a plugin. `None` when it is not one, or ends in the middle of a record.
fn read_from(mut file: impl Read + Seek, len: u64) -> Option<Facts> {
    const HEAD: usize = 24;
    let mut head = [0u8; HEAD];
    let word = |h: &[u8; HEAD], at: usize| u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
    file.read_exact(&mut head).ok()?;
    let size = word(&head, 4);
    if &head[..4] != b"TES4" || u64::from(size) > len {
        return None;
    }
    let mut header = vec![0; size as usize];
    file.read_exact(&mut header).ok()?;
    let mut out = Facts { masters: masters(&header), ..Facts::default() };
    let mut at = HEAD as u64 + u64::from(size);
    while at + HEAD as u64 <= len {
        file.read_exact(&mut head).ok()?;
        at += HEAD as u64;
        // A group is only a heading: what is in it comes next.
        if &head[..4] == b"GRUP" {
            continue;
        }
        let (size, id) = (word(&head, 4), word(&head, 12));
        match &head[..4] {
            b"WTHR" | b"CLMT" => out.weather += 1,
            b"LGTM" | b"IMGS" => out.lighting += 1,
            _ => {}
        }
        match out.masters.get((id >> 24) as usize) {
            Some(master) => {
                out.over += 1;
                if !matches!(&head[..4], b"CELL" | b"WRLD" | b"LAND" | b"NAVM" | b"NAVI" | b"DIAL") {
                    out.changes.push(place(master, id));
                }
            }
            None => out.own += 1,
        }
        at += u64::from(size);
        if at > len {
            return None;
        }
        file.seek_relative(i64::from(size)).ok()?;
    }
    out.changes.sort_unstable();
    out.changes.dedup();
    Some(out)
}

/// The facts of the plugin at `path`, kept by its size and time.
pub fn read(path: &Path) -> Option<Arc<Facts>> {
    type Known = HashMap<PathBuf, ((u64, Option<SystemTime>), Option<Arc<Facts>>)>;
    static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
    let meta = std::fs::metadata(path).ok()?;
    let stamp = (meta.len(), meta.modified().ok());
    let known = KNOWN.get_or_init(Default::default);
    if let Some((_, facts)) = known.lock().ok()?.get(path).filter(|(was, _)| *was == stamp) {
        return facts.clone();
    }
    let facts = std::fs::File::open(path).ok().and_then(|f| read_from(BufReader::with_capacity(1 << 16, f), meta.len())).map(Arc::new);
    if let Ok(mut known) = known.lock() {
        known.insert(path.to_path_buf(), (stamp, facts.clone()));
    }
    facts
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn record(kind: &[u8; 4], id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = kind.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend([0; 4]);
        out.extend(id.to_le_bytes());
        out.extend([0; 8]);
        out.extend(data);
        out
    }

    /// A plugin with these masters and records, in one group.
    pub(crate) fn plugin(masters: &[&str], records: &[(&[u8; 4], u32)]) -> Vec<u8> {
        let mut head = Vec::new();
        for m in masters {
            head.extend(b"MAST");
            head.extend((m.len() as u16 + 1).to_le_bytes());
            head.extend(m.bytes());
            head.push(0);
        }
        let mut out = record(b"TES4", 0, &head);
        out.extend(b"GRUP");
        out.extend([0; 20]);
        for (kind, id) in records {
            out.extend(record(kind, *id, b"data"));
        }
        out
    }

    fn facts(masters: &[&str], records: &[(&[u8; 4], u32)]) -> Facts {
        let bytes = plugin(masters, records);
        read_from(std::io::Cursor::new(&bytes), bytes.len() as u64).unwrap()
    }

    #[test]
    fn a_plugin_is_told_by_its_records() {
        let base = "FalloutNV.esm";
        let some = |kind: &'static [u8; 4], n: u32, from: u32| (0..n).map(|i| (kind, from + i)).collect::<Vec<_>>();
        assert_eq!(facts(&[base], &some(b"WTHR", 4, 1)).kind(), Some("weather"));
        assert_eq!(facts(&[base], &some(b"LGTM", 12, 1)).kind(), Some("lighting"));
        // A few weathers in a big lighting mod do not make it one about weather.
        assert_eq!(facts(&[base], &[some(b"WTHR", 5, 1), some(b"IMGS", 30, 9)].concat()).kind(), Some("lighting"));
        assert_eq!(facts(&[base], &some(b"LGTM", 2, 1)).kind(), None);
        // A big one that only changes the game mends it; one that adds as much does not.
        assert_eq!(facts(&[base], &some(b"WEAP", 3000, 1)).kind(), Some("fixes"));
        assert_eq!(facts(&[base], &[some(b"WEAP", 3000, 1), some(b"WEAP", 3000, 0x0100_0001)].concat()).kind(), None);
        // A patch needs a mod, not only the game, and mostly changes what others made.
        assert_eq!(facts(&[base, "Guns.esp"], &some(b"WEAP", 5, 0x0100_0001)).kind(), Some("patch"));
        assert_eq!(facts(&[base], &some(b"WEAP", 5, 1)).kind(), None);
        assert_eq!(facts(&[base, "Guns.esp"], &[some(b"WEAP", 5, 0x0100_0001), some(b"WEAP", 5, 0x0200_0001)].concat()).kind(), None);
    }

    #[test]
    fn the_records_two_plugins_both_change_are_counted() {
        // The same weapon of Guns.esp, which is another number in each one's list of masters.
        let a = facts(&["FalloutNV.esm", "Guns.esp"], &[(b"WEAP", 0x0100_0005), (b"NPC_", 7), (b"CELL", 8)]);
        let b = facts(&["guns.esp"], &[(b"WEAP", 5), (b"CELL", 0x0000_0008)]);
        assert_eq!((a.changes.len(), shared(&a, &b)), (2, 1));
        assert_eq!(shared(&a, &facts(&["FalloutNV.esm"], &[(b"CELL", 8)])), 0);
    }

    #[test]
    fn what_is_no_plugin_or_is_cut_short_says_nothing() {
        let whole = plugin(&["FalloutNV.esm"], &[(b"WEAP", 1), (b"WEAP", 2)]);
        assert!(read_from(std::io::Cursor::new(b"x"), 1).is_none());
        assert!(read_from(std::io::Cursor::new(&whole[..whole.len() - 1]), whole.len() as u64 - 1).is_none());
    }
}
