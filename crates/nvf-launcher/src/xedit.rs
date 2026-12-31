//! Opening xEdit on the player's own list. xEdit reads one `Data` folder, and the mods are in
//! folders of their own, so it gets a `Data` of copies: every plugin that is on, in the list's
//! order. What it changed is found afterwards and goes back where it came from, when the player
//! says so. Neither the mods nor the game's folder is written to while xEdit is open.

use fnv_install::plugins;
use std::collections::HashMap;
use std::io::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The folder in the launcher's home that all of this is in.
pub const DIR: &str = "xedit";
/// What was copied and what it was then: there until its changes are dealt with.
const STARTED: &str = "started.txt";
/// The master flag, in the fifth to eighth byte after a plugin's first four.
const MASTER: u8 = 1;
const FLAG_AT: usize = 8;

/// A plugin that is on: the file the game reads, and the mod it is in (none: the game's own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub from: PathBuf,
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Goes back to a mod's own file. True: that file was changed by something else meanwhile.
    Back(Item, bool),
    /// The game's own plugin: the game's folder stays as it is, so it becomes a mod.
    OfGame,
    /// A plugin that was not there.
    New,
    /// Any other file.
    Other,
    /// A save that xEdit began and did not finish, as when it crashed. Never put in a mod.
    Unfinished,
}

/// What xEdit left: the path below its `Data`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub file: String,
    pub kind: Kind,
}

struct Started {
    item: Item,
    /// The file it was copied from, and the copy as it was last dealt with.
    was: u64,
    copy: u64,
    /// The master flag was taken off the copy, for xEdit's order.
    flag: bool,
}

impl Started {
    fn line(&self) -> String {
        format!("{:x}\t{:x}\t{}\t{}\t{}\t{}\n", self.was, self.copy, if self.flag { "flag" } else { "-" }, self.item.owner, self.item.name, self.item.from.display())
    }
}

/// Whether `program` is xEdit, under one of the names that can edit New Vegas.
pub fn is_xedit(program: &Path) -> bool {
    let name = program.file_stem().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["fnvedit", "xfoedit", "xedit"].iter().any(|n| name.starts_with(n))
}

/// The switches that say what xEdit reads and writes, which are ours to set, and those for another
/// game than New Vegas.
const OURS: &[&str] = &["d", "p", "i", "c", "t", "b", "g", "m"];
const GAMES: &[&str] = &["fo3", "fo4", "fo4vr", "fo76", "sf1", "sse", "tes3", "tes4", "tes4r", "tes5", "tes5vr", "enderal", "enderalse"];

/// `own` as the player wrote it, without the switches that would send xEdit to other folders or
/// to another game, and those switches.
pub fn own_arguments(own: &str) -> (String, Vec<String>) {
    let (mut words, mut quoted, mut open) = (Vec::<String>::new(), false, false);
    for c in own.chars() {
        quoted ^= c == '"';
        if c.is_whitespace() && !quoted {
            open = false;
        } else {
            if !std::mem::replace(&mut open, true) {
                words.push(String::new());
            }
            words.last_mut().expect("just pushed").push(c);
        }
    }
    let (mut kept, mut dropped) = (Vec::new(), Vec::new());
    let mut path_next = false;
    for word in words {
        let bare = word.trim_matches('"').to_lowercase();
        let switch = bare.strip_prefix(['-', '/']);
        // A path that was meant for the switch before it, with a space between.
        if std::mem::take(&mut path_next) && switch.is_none() {
            dropped.push(word);
            continue;
        }
        let ours = switch.is_some_and(|s| s.split_once(':').is_some_and(|(name, _)| OURS.contains(&name)) || GAMES.contains(&s));
        path_next = ours && bare.ends_with(':');
        if ours { dropped.push(word) } else { kept.push(word) }
    }
    (kept.join(" "), dropped)
}

/// xEdit's switches, each path with a slash at its end as it wants them, then the player's own.
pub fn arguments(program: &Path, dir: &Path, own: &str) -> String {
    let at = |name: &str| format!("\"{}{}\"", dir.join(name).display(), std::path::MAIN_SEPARATOR);
    let file = |name: &str| format!("\"{}\"", dir.join(name).display());
    // Quick Auto Clean asks which plugin to clean.
    let auto = if program.to_string_lossy().to_lowercase().contains("autoclean") { "" } else { " -autoload" };
    let own = own_arguments(own).0;
    format!("-FNV{auto} -D:{} -P:{} -I:{} -C:{} -T:{} -B:{} {own}", at("Data"), file("plugins.txt"), file("Fallout.ini"), at("cache"), at("temp"), at("xEdit's own backups")).trim_end().to_string()
}

/// `name` as xEdit reads it from a plugin list: in the system's code page, one that has every
/// letter of it. None when it has not.
#[cfg(windows)]
pub fn in_code_page(name: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Globalization::{WideCharToMultiByte, CP_ACP, WC_NO_BEST_FIT_CHARS};
    if name.is_ascii() {
        return Some(name.as_bytes().to_vec());
    }
    let wide: Vec<u16> = name.encode_utf16().collect();
    let mut out = vec![0u8; wide.len() * 4];
    let mut missing = 0;
    // SAFETY: both buffers are live for the call and their lengths are given with them; `missing`
    // is a live BOOL that the call may write.
    #[allow(unsafe_code)]
    let len = unsafe { WideCharToMultiByte(CP_ACP, WC_NO_BEST_FIT_CHARS, wide.as_ptr(), wide.len() as i32, out.as_mut_ptr(), out.len() as i32, std::ptr::null(), &mut missing) };
    out.truncate(usize::try_from(len).unwrap_or(0));
    (len > 0 && missing == 0).then_some(out)
}

/// xEdit is a Windows program: elsewhere the button is not there.
#[cfg(not(windows))]
pub fn in_code_page(name: &str) -> Option<Vec<u8>> {
    name.is_ascii().then(|| name.as_bytes().to_vec())
}

fn at<'a>(path: &'a Path) -> impl Fn(Error) -> String + 'a {
    move |e| format!("{}: {e}", path.display())
}

/// The same number for the same bytes, in every version of the launcher.
fn mark(bytes: &[u8]) -> u64 {
    let (words, rest) = bytes.as_chunks::<8>();
    let step = |h: u64, w: u64| (h ^ w).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23);
    let h = words.iter().fold(0xcbf2_9ce4_8422_2325 ^ bytes.len() as u64, |h, w| step(h, u64::from_le_bytes(*w)));
    rest.iter().fold(h, |h, b| step(h, u64::from(*b)))
}

fn is_master(bytes: &[u8]) -> bool {
    bytes.starts_with(b"TES4") && bytes.get(FLAG_AT).is_some_and(|b| b & MASTER != 0)
}

/// `items` without those the game leaves out: the ones whose masters are not above them.
pub fn with_masters(items: Vec<Item>) -> Vec<Item> {
    let mut have: Vec<String> = Vec::new();
    items
        .into_iter()
        .filter(|item| {
            let whole = plugins::master_names(&item.from).iter().all(|m| have.contains(&m.to_lowercase()));
            if whole {
                have.push(item.name.to_lowercase());
            }
            whole
        })
        .collect()
}

/// Makes the `Data` of copies in `dir`. `ini`: the game's `Fallout_default.ini`.
pub fn prepare(dir: &Path, items: &[Item], ini: &Path) -> Result<(), String> {
    let data = dir.join("Data");
    clear(dir)?;
    for name in ["Data", "cache", "temp", "xEdit's own backups"] {
        std::fs::create_dir_all(dir.join(name)).map_err(at(dir))?;
    }
    // For New Vegas xEdit goes by the files' dates, a minute apart here, and puts the plugins
    // with the master flag first. The game goes by the list alone, so the flag comes off the
    // copies that would move.
    let first = SystemTime::now() - Duration::from_secs(60 * (items.len() as u64 + 60));
    let mut plain_above = false;
    let (mut list, mut started) = (Vec::new(), String::new());
    for (n, item) in items.iter().enumerate() {
        let mut bytes = std::fs::read(&item.from).map_err(at(&item.from))?;
        let was = mark(&bytes);
        let master = is_master(&bytes);
        if master && plain_above {
            bytes[FLAG_AT] &= !MASTER;
        }
        plain_above |= !master;
        let to = data.join(&item.name);
        std::fs::write(&to, &bytes).map_err(at(&to))?;
        std::fs::File::options().write(true).open(&to).and_then(|f| f.set_modified(first + Duration::from_secs(60 * n as u64))).map_err(at(&to))?;
        let name = in_code_page(&item.name).ok_or_else(|| format!("{}: xEdit can't read this name.", item.name))?;
        list.extend(name.into_iter().chain(*b"\r\n"));
        started += &Started { item: item.clone(), was, copy: mark(&bytes), flag: master && !is_master(&bytes) }.line();
    }
    std::fs::write(dir.join("plugins.txt"), list).map_err(at(dir))?;
    if ini.is_file() {
        std::fs::copy(ini, dir.join("Fallout.ini")).map_err(at(ini))?;
    }
    std::fs::write(dir.join(STARTED), started).map_err(at(dir))
}

/// Whether a program has the copies open: a folder with an open file in it can't be renamed.
pub fn in_use(dir: &Path) -> bool {
    let (data, aside) = (dir.join("Data"), dir.join("Data in use"));
    // Left by a check that was cut short.
    if aside.exists() && !data.exists() {
        let _ = std::fs::rename(&aside, &data);
    }
    data.exists() && (std::fs::rename(&data, &aside).is_err() || std::fs::rename(&aside, &data).is_err())
}

/// Throws the copies away. An error when xEdit has them open. What was started is forgotten last:
/// while the copies are there, what changes in them is still asked about.
pub fn clear(dir: &Path) -> Result<(), String> {
    let (data, old) = (dir.join("Data"), dir.join("old"));
    if old.exists() {
        std::fs::remove_dir_all(&old).map_err(at(&old))?;
    }
    if data.exists() {
        std::fs::rename(&data, &old).map_err(|_| "xEdit still has your plugins open. Close it first.".to_string())?;
        let _ = std::fs::remove_file(dir.join(STARTED));
        std::fs::remove_dir_all(&old).map_err(at(&old))?;
    }
    let _ = std::fs::remove_file(dir.join(STARTED));
    Ok(())
}

/// Keeps that `change` is dealt with as it is now, saved into `to` or (none) put aside: it is not
/// asked about again unless xEdit writes it once more.
pub fn dealt(dir: &Path, change: &Change, to: Option<&Item>) -> Result<(), String> {
    let read = |path: &Path| std::fs::read(path).map(|b| mark(&b)).map_err(at(path));
    let copy = read(&dir.join("Data").join(&change.file))?;
    let mut all = started(dir);
    let at_ = all.iter().position(|s| s.item.name.eq_ignore_ascii_case(&change.file));
    let mut now = at_.map(|i| all.remove(i)).unwrap_or_else(|| Started { item: Item { name: change.file.clone(), from: PathBuf::new(), owner: String::new() }, was: 0, copy, flag: false });
    now.copy = copy;
    if let Some(to) = to {
        now.was = read(&to.from)?;
        now.item = Item { name: change.file.clone(), ..to.clone() };
    }
    all.push(now);
    let path = dir.join(STARTED);
    fnv_install::write_whole(&path, all.iter().map(Started::line).collect::<String>().as_bytes()).map_err(|e| e.to_string())
}

fn started(dir: &Path) -> Vec<Started> {
    let text = std::fs::read_to_string(dir.join(STARTED)).unwrap_or_default();
    let line = |l: &str| {
        let mut part = l.splitn(6, '\t');
        let mut number = || u64::from_str_radix(part.next()?, 16).ok();
        let (was, copy) = (number()?, number()?);
        let flag = part.next()? == "flag";
        let (owner, name, from) = (part.next()?.to_string(), part.next()?.to_string(), PathBuf::from(part.next()?));
        Some(Started { item: Item { name, from, owner }, was, copy, flag })
    };
    text.lines().filter_map(line).collect()
}

/// What is in the `Data` of copies now that was not, or is no longer what it was.
pub fn changes(dir: &Path) -> Vec<Change> {
    let data = dir.join("Data");
    let started = started(dir);
    if started.is_empty() {
        return Vec::new();
    }
    let known: HashMap<String, &Started> = started.iter().map(|s| (s.item.name.to_lowercase(), s)).collect();
    let now = |path: &Path| std::fs::read(path).ok().map(|b| mark(&b));
    let mut out = Vec::new();
    for (key, (file, ..)) in crate::new_files::list(&data) {
        let kind = match known.get(&key) {
            Some(s) if now(&data.join(&file)) == Some(s.copy) => continue,
            // Not one that was copied here: a new file, put aside before.
            Some(s) if !s.item.from.as_os_str().is_empty() && s.item.owner.is_empty() => Kind::OfGame,
            Some(s) if !s.item.from.as_os_str().is_empty() => Kind::Back(s.item.clone(), now(&s.item.from) != Some(s.was)),
            // xEdit writes a save under another name first, and gives it its own as it closes.
            _ if key.contains(".save.") => Kind::Unfinished,
            // Its copy of what it saved over.
            _ if key.contains(".backup.") => continue,
            _ if plugins::is_plugin(&file) => Kind::New,
            _ => Kind::Other,
        };
        out.push(Change { file, kind });
    }
    out
}

/// Writes one change to `to`, whole or not at all. What was there goes to `backup` first.
pub fn keep(dir: &Path, change: &Change, to: &Path, backup: &Path) -> Result<(), String> {
    let from = dir.join("Data").join(&change.file);
    let mut bytes = std::fs::read(&from).map_err(at(&from))?;
    // The flag that was only taken off for xEdit's order.
    let lost = started(dir).iter().any(|s| s.item.name.eq_ignore_ascii_case(&change.file) && s.flag);
    if lost && bytes.len() > FLAG_AT {
        bytes[FLAG_AT] |= MASTER;
    }
    if to.exists() {
        backup.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::copy(to, backup)).map_err(at(backup))?;
    }
    to.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(at(to))?;
    fnv_install::write_whole(to, &bytes).map_err(|e| e.to_string())
}

/// Puts a change that is not wanted aside, so that nothing made in xEdit is lost.
pub fn put_aside(dir: &Path, change: &Change, stamp: &str) -> Result<(), String> {
    let to = dir.join("not saved").join(stamp).join(&change.file);
    to.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(at(&to))?;
    std::fs::copy(dir.join("Data").join(&change.file), &to).map(|_| ()).map_err(at(&to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(flag: u8, text: &str) -> Vec<u8> {
        [b"TES4\0\0\0\0", &[flag, 0, 0, 0][..], &[0; 12], text.as_bytes()].concat()
    }

    fn made(name: &str) -> (PathBuf, Vec<Item>) {
        let root = std::env::temp_dir().join(format!("nvf-xedit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let file = |owner: &str, name: &str, flag: u8| {
            let dir = if owner.is_empty() { root.join("Game") } else { root.join("mods").join(owner) };
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(name), plugin(flag, name)).unwrap();
            Item { name: name.into(), from: dir.join(name), owner: owner.into() }
        };
        let items = vec![file("", "Game.esm", 1), file("A", "Zed.esp", 0), file("B", "Flagged.esp", 1), file("C", "Last.esp", 0)];
        (root, items)
    }

    #[test]
    fn xedit_is_known_by_its_names() {
        for name in ["FNVEdit.exe", "xFOEdit64.exe", "xEdit.exe", "FNVEditQuickAutoClean.exe"] {
            assert!(is_xedit(Path::new(name)), "{name}");
        }
        assert!(!is_xedit(Path::new("SSEEdit.exe")) && !is_xedit(Path::new("BSArch.exe")));
        assert!(arguments(Path::new("FNVEdit.exe"), Path::new("a b"), "-x").contains("-autoload"));
        assert!(!arguments(Path::new("FNVEditQuickAutoClean.exe"), Path::new("a b"), "").contains("-autoload"));
    }

    #[test]
    fn the_copies_are_in_the_lists_order() {
        let (root, items) = made("order");
        let dir = root.join("home/xedit");
        prepare(&dir, &items, &root.join("none.ini")).unwrap();
        let time = |n: &str| std::fs::metadata(dir.join("Data").join(n)).unwrap().modified().unwrap();
        assert!(items.windows(2).all(|w| time(&w[0].name) < time(&w[1].name)));
        assert_eq!(std::fs::read_to_string(dir.join("plugins.txt")).unwrap(), "Game.esm\r\nZed.esp\r\nFlagged.esp\r\nLast.esp\r\n");
        // Only the one that xEdit would move up loses its flag, and that is no change.
        let flag = |n: &str| is_master(&std::fs::read(dir.join("Data").join(n)).unwrap());
        assert!(flag("Game.esm") && !flag("Flagged.esp"));
        assert_eq!(changes(&dir), []);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn changes_go_back_where_they_came_from() {
        let (root, items) = made("back");
        let dir = root.join("home/xedit");
        prepare(&dir, &items, &root.join("none.ini")).unwrap();
        let data = dir.join("Data");
        std::fs::write(data.join("Flagged.esp"), plugin(0, "edited")).unwrap();
        std::fs::write(data.join("Game.esm"), plugin(1, "cleaned")).unwrap();
        std::fs::write(data.join("Mine.esp"), plugin(0, "mine")).unwrap();
        std::fs::write(data.join("Zed.esp.save.2026_01_02"), "half").unwrap();
        std::fs::create_dir_all(data.join("meshes")).unwrap();
        std::fs::write(data.join("meshes/lod.nif"), "lod").unwrap();
        let found = changes(&dir);
        let kind = |n: &str| found.iter().find(|c| c.file == n).map(|c| c.kind.clone());
        assert_eq!(found.len(), 5);
        assert_eq!(kind("Zed.esp.save.2026_01_02"), Some(Kind::Unfinished), "it may be the only copy there is");
        assert_eq!(kind("Flagged.esp"), Some(Kind::Back(items[2].clone(), false)));
        assert_eq!((kind("Game.esm"), kind("Mine.esp"), kind("meshes/lod.nif")), (Some(Kind::OfGame), Some(Kind::New), Some(Kind::Other)));

        // Back with its flag, and the old one kept.
        let change = found.iter().find(|c| c.file == "Flagged.esp").unwrap();
        let backup = root.join("kept/Flagged.esp");
        keep(&dir, change, &items[2].from, &backup).unwrap();
        assert_eq!(std::fs::read(&items[2].from).unwrap(), plugin(1, "edited"));
        assert_eq!(std::fs::read(&backup).unwrap(), plugin(1, "Flagged.esp"));
        // Nothing else was touched.
        assert_eq!(std::fs::read(&items[0].from).unwrap(), plugin(1, "Game.esm"));
        put_aside(&dir, &found[0], "now").unwrap();
        assert!(dir.join("not saved/now").join(&found[0].file).is_file());

        // Something else wrote the mod's file while xEdit was open.
        std::fs::write(&items[1].from, plugin(0, "newer")).unwrap();
        std::fs::write(data.join("Zed.esp"), plugin(0, "edited too")).unwrap();
        assert!(changes(&dir).iter().any(|c| c.kind == Kind::Back(items[1].clone(), true)));
        clear(&dir).unwrap();
        assert!(!data.exists() && changes(&dir).is_empty() && dir.join("not saved").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_players_own_switches_cannot_send_xedit_elsewhere() {
        let dir = Path::new("a b");
        let own = r#"-D:"C:\Game Folder\Data" -quickshowconflicts -p: C:\list.txt /G:x -TES5 -l:english "-I:C:\my ini""#;
        let (kept, dropped) = own_arguments(own);
        assert_eq!(kept, "-quickshowconflicts -l:english");
        assert_eq!(dropped, [r#"-D:"C:\Game Folder\Data""#, "-p:", r"C:\list.txt", "/G:x", "-TES5", r#""-I:C:\my ini""#]);
        let all = arguments(Path::new("FNVEdit.exe"), dir, own);
        assert_eq!(all.to_lowercase().matches("-d:").count(), 1, "{all}");
        assert!(all.ends_with("-quickshowconflicts -l:english") && !all.contains("Game Folder"));
        assert_eq!(own_arguments("-FNV -autoload").1, Vec::<String>::new());
    }

    #[test]
    fn what_was_dealt_with_is_asked_about_again_only_when_it_changes() {
        let (root, items) = made("dealt");
        let dir = root.join("home/xedit");
        prepare(&dir, &items, &root.join("none.ini")).unwrap();
        let data = dir.join("Data");
        std::fs::write(data.join("Flagged.esp"), plugin(0, "one")).unwrap();
        std::fs::write(data.join("Mine.esp"), plugin(0, "mine")).unwrap();
        std::fs::write(data.join("Last.esp"), plugin(0, "no")).unwrap();
        // The launcher was closed, xEdit is still open: saved, saved and put aside.
        for change in changes(&dir) {
            let to = match change.file.as_str() {
                "Last.esp" => None,
                "Mine.esp" => Some(Item { name: "Mine.esp".into(), from: root.join("mods/Mine/Mine.esp"), owner: "Mine".into() }),
                _ => Some(items[2].clone()),
            };
            match &to {
                Some(to) => keep(&dir, &change, &to.from, &root.join("kept").join(&change.file)).unwrap(),
                None => put_aside(&dir, &change, "now").unwrap(),
            }
            dealt(&dir, &change, to.as_ref()).unwrap();
        }
        assert_eq!(changes(&dir), []);
        // Then xEdit saves two of them once more. Neither is lost, and each goes where it belongs.
        std::fs::write(data.join("Mine.esp"), plugin(0, "mine again")).unwrap();
        std::fs::write(data.join("Flagged.esp"), plugin(0, "two")).unwrap();
        std::fs::write(data.join("Last.esp"), plugin(0, "maybe")).unwrap();
        let found = changes(&dir);
        let kind = |n: &str| found.iter().find(|c| c.file == n).map(|c| c.kind.clone());
        assert!(matches!(kind("Mine.esp"), Some(Kind::Back(item, false)) if item.owner == "Mine"));
        assert_eq!(kind("Last.esp"), Some(Kind::Back(items[3].clone(), false)));
        for (n, name) in [(2, "Flagged.esp"), (3, "Last.esp")] {
            keep(&dir, found.iter().find(|c| c.file == name).unwrap(), &items[n].from, &root.join("kept2").join(name)).unwrap();
        }
        assert!(is_master(&std::fs::read(&items[2].from).unwrap()), "its flag is back the second time too");
        assert!(!is_master(&std::fs::read(&items[3].from).unwrap()), "and one that had none gets none");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn copies_that_are_open_are_left_alone() {
        let (root, items) = made("open");
        let dir = root.join("home/xedit");
        prepare(&dir, &items, &root.join("none.ini")).unwrap();
        std::fs::write(dir.join("Data/Zed.esp"), plugin(0, "edited")).unwrap();
        assert!(!in_use(&dir));
        let open = std::fs::File::open(dir.join("Data/Zed.esp")).unwrap();
        assert!(in_use(&dir) && clear(&dir).is_err());
        assert_eq!(changes(&dir).len(), 1, "what it changed is still known");
        drop(open);
        // A check that was cut short between its two renames.
        std::fs::rename(dir.join("Data"), dir.join("Data in use")).unwrap();
        assert!(!in_use(&dir) && changes(&dir).len() == 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_name_is_whole_in_the_code_page_or_not_there() {
        assert_eq!(in_code_page("Plain.esp").as_deref(), Some(&b"Plain.esp"[..]));
        // In no code page but UTF-8, which Windows can be set to use for all of them.
        let name = "\u{1F335}.esp";
        assert!(in_code_page(name).is_none_or(|b| b == name.as_bytes()));
    }
}
