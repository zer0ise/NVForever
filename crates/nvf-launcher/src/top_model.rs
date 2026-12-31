//! Top Model: every copy of a model or texture, which one the game uses, and making it use
//! another. The other mods' copies are renamed to `<name>.hidden`, which the game and the launcher
//! pass over, so the chosen one wins whatever the mod order is later; nothing is deleted or changed inside, and each change can be undone.
//!
//! What wins: the loose file of the lowest mod that is on; without one, an archive's.

use fnv_install::plugins::mod_content_root;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// What a file that is passed over ends in.
pub const HIDDEN: &str = ".hidden";
/// The changes that can be undone, in the launcher's home.
pub const LOG: &str = "top-model.json";
/// The fights the player settled by keeping the winner, a mark a line.
pub const KEPT: &str = "top-model-kept.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum At {
    Loose,
    Hidden,
    /// In this one of [`Index::archives`].
    Packed(usize),
}

/// One copy of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Copy {
    /// The mod it is from, or `None` for the game's own.
    pub owner: Option<usize>,
    pub at: At,
    /// Whether the game could use it: its mod is on and it is not hidden.
    pub live: bool,
}

/// A mod as the index is made from it.
pub struct ModIn {
    pub name: String,
    pub on: bool,
    /// Its loose files by [`mod_file_keys`](crate::app), `/` and lower case.
    pub files: Vec<String>,
}

/// A file that two or more mods in use have, and not the same one.
#[derive(Clone, Debug, PartialEq)]
pub struct Fight {
    /// The model or texture; of a texture's maps, the picture itself when it differs.
    pub key: String,
    /// Its mods, the winner first.
    pub mods: Vec<usize>,
    /// A number for exactly these copies: others are another fight.
    pub mark: u64,
}

#[derive(Default)]
pub struct Index {
    root: PathBuf,
    /// The mod list, top first: a later one wins.
    pub mods: Vec<(String, bool)>,
    loose: BTreeMap<String, Vec<usize>>,
    hidden: BTreeMap<String, Vec<usize>>,
    /// Each archive with its mod, in the order that wins last.
    pub archives: Vec<(Option<usize>, PathBuf)>,
    packed: HashMap<String, Vec<usize>>,
    /// Every model and texture there is, sorted.
    pub all: Vec<String>,
}

/// One rename: the mod, the file, and whether it is hidden or brought back.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Rename {
    pub owner: String,
    pub key: String,
    pub hide: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub when: String,
    pub what: String,
    pub files: Vec<Rename>,
}

pub fn is_model(key: &str) -> bool {
    key.ends_with(".nif")
}

fn wanted(key: &str) -> bool {
    key.contains('/') && (is_model(key) || key.ends_with(".dds"))
}

/// The picture a texture's extra map belongs to: `a_n.dds` to `a.dds`. Others are their own.
pub fn base(key: &str) -> String {
    let Some(stem) = key.strip_suffix(".dds") else { return key.to_string() };
    const MAPS: [&str; 9] = ["_n", "_g", "_m", "_e", "_em", "_p", "_s", "_sk", "_hl"];
    match MAPS.iter().find_map(|m| stem.strip_suffix(m)) {
        Some(stem) => format!("{stem}.dds"),
        None => key.to_string(),
    }
}

/// `key` below `root`, whatever case the disk has it in.
fn real(root: &Path, key: &str) -> PathBuf {
    let straight = root.join(key);
    if cfg!(windows) || straight.exists() { straight } else { as_written(root, key) }
}

/// The names in folders, by their lower case: for many files of the same folders.
type Names = HashMap<PathBuf, HashMap<String, std::ffi::OsString>>;

/// `key` below `root` in the letters the disk has: a rename must not change them.
fn as_written(root: &Path, key: &str) -> PathBuf {
    as_known(root, key, &mut Names::new())
}

fn as_known(root: &Path, key: &str, names: &mut Names) -> PathBuf {
    key.split('/').fold(root.to_path_buf(), |dir, part| {
        let there = names.entry(dir.clone()).or_insert_with(|| std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| (e.file_name().to_string_lossy().to_ascii_lowercase(), e.file_name())).collect());
        there.get(&part.to_ascii_lowercase()).map_or_else(|| dir.join(part), |name| dir.join(name))
    })
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    use std::io::Read;
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if size(a).is_none() || size(a) != size(b) {
        return false;
    }
    let (Ok(mut a), Ok(mut b)) = (std::fs::File::open(a), std::fs::File::open(b)) else { return false };
    let (mut x, mut y) = (vec![0; 1 << 18], vec![0; 1 << 18]);
    loop {
        let Ok(n) = a.read(&mut x) else { return false };
        if n == 0 {
            return true;
        }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return false;
        }
    }
}

impl Index {
    /// Reads the archives of the mods and of the game's `data`. The loose files are known.
    pub fn new(root: &Path, mods: Vec<ModIn>, data: Option<&Path>) -> Index {
        let mut out = Index { root: root.to_path_buf(), ..Index::default() };
        let bsas = |dir: &Path| -> Vec<PathBuf> {
            let mut found: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bsa"))).collect();
            found.sort_by_key(|p| p.file_name().map(|n| n.to_ascii_lowercase()));
            found
        };
        // The game's own first, its update over the rest.
        let mut own = data.map(bsas).unwrap_or_default();
        own.sort_by_key(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("update.bsa")));
        out.archives.extend(own.into_iter().map(|p| (None, p)));
        for (i, m) in mods.into_iter().enumerate() {
            for key in m.files {
                if let Some(shown) = key.strip_suffix(HIDDEN).filter(|k| wanted(k)) {
                    out.hidden.entry(shown.to_string()).or_default().push(i);
                } else if wanted(&key) {
                    out.loose.entry(key).or_default().push(i);
                }
            }
            out.archives.extend(bsas(&mod_content_root(&root.join(&m.name))).into_iter().map(|p| (Some(i), p)));
            out.mods.push((m.name, m.on));
        }
        for (n, (_, path)) in out.archives.iter().enumerate() {
            let Ok(archive) = fnv_bsa::Archive::open(path) else { continue };
            for entry in archive.entries() {
                let key = entry.path().replace('\\', "/").to_ascii_lowercase();
                if wanted(&key) {
                    out.packed.entry(key).or_default().push(n);
                }
            }
        }
        let all: BTreeSet<&String> = out.loose.keys().chain(out.hidden.keys()).chain(out.packed.keys()).collect();
        out.all = all.into_iter().cloned().collect();
        out
    }

    fn on(&self, i: usize) -> bool {
        self.mods.get(i).is_some_and(|(_, on)| *on)
    }

    fn path(&self, i: usize, key: &str) -> PathBuf {
        real(&mod_content_root(&self.root.join(&self.mods[i].0)), key)
    }

    /// Where a loose copy's file is.
    pub fn file_of(&self, key: &str, copy: &Copy) -> Option<PathBuf> {
        copy.owner.filter(|_| copy.at == At::Loose).map(|i| self.path(i, key))
    }

    /// A mod got the loose file `key`, or lost it.
    pub fn loose_file(&mut self, owner: &str, key: &str, there: bool) {
        let Some(i) = self.mods.iter().position(|(n, _)| n == owner) else { return };
        let mods = self.loose.entry(key.to_string()).or_default();
        mods.retain(|&m| m != i);
        if there {
            mods.push(i);
            mods.sort_unstable();
        }
        if mods.is_empty() {
            self.loose.remove(key);
        }
    }

    /// The mods in use with a loose copy, the winner first.
    fn using(&self, key: &str) -> Vec<usize> {
        self.loose.get(key).into_iter().flatten().rev().copied().filter(|&i| self.on(i)).collect()
    }

    /// Every copy of `key`: the one the game uses first, then in the order they would follow, then
    /// the ones out of use.
    pub fn copies(&self, key: &str) -> Vec<Copy> {
        let loose = |of: &BTreeMap<String, Vec<usize>>, at: At| -> Vec<Copy> { of.get(key).into_iter().flatten().rev().map(|&i| Copy { owner: Some(i), at, live: at == At::Loose && self.on(i) }).collect() };
        let packed = self.packed.get(key).into_iter().flatten().rev().map(|&n| {
            let owner = self.archives[n].0;
            Copy { owner, at: At::Packed(n), live: owner.is_none_or(|i| self.on(i)) }
        });
        let mut out: Vec<Copy> = loose(&self.loose, At::Loose).into_iter().chain(packed).chain(loose(&self.hidden, At::Hidden)).collect();
        out.sort_by_key(|c| !c.live);
        out
    }

    pub fn owner_name(&self, copy: &Copy) -> &str {
        copy.owner.map_or("The game's own", |i| self.mods[i].0.as_str())
    }

    /// The copy's bytes.
    pub fn read(&self, key: &str, copy: &Copy) -> Result<Vec<u8>, String> {
        let file = |key: &str| copy.owner.ok_or_else(|| "It is in no mod.".to_string()).map(|i| self.path(i, key)).and_then(|p| std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display())));
        match copy.at {
            At::Loose => file(key),
            At::Hidden => file(&format!("{key}{HIDDEN}")),
            At::Packed(n) => {
                let mut archive = fnv_bsa::Archive::open(&self.archives[n].1).map_err(|e| e.to_string())?;
                let (folder, at) = archive.find(key).ok_or("It is not in its archive any more.")?;
                let record = archive.entries().find(|e| e.folder_index == folder && e.file_index == at).map(|e| e.record.clone()).ok_or("It is not in its archive any more.")?;
                archive.extract(&record).map_err(|e| e.to_string())
            }
        }
    }

    /// What the game reads for `key`.
    pub fn used(&self, key: &str) -> Option<Vec<u8>> {
        self.copies(key).into_iter().find(|c| c.live).and_then(|c| self.read(key, &c).ok())
    }

    /// Puts one copy of a model in the empty folder `dir`, with the textures and the skeleton the
    /// game would use for it. A number for all of it: the same one makes the same picture.
    pub fn stage(&self, dir: &Path, key: &str, copy: &Copy) -> Result<u64, String> {
        let put = |key: &str, bytes: &[u8]| {
            let path = dir.join(key);
            path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes)).map_err(|e| format!("{}: {e}", path.display()))
        };
        let model = self.read(key, copy)?;
        put(key, &model)?;
        let mut mark = crate::top_model::mark(&[key.as_bytes(), &model]);
        let mut add = |key: String| -> Result<(), String> {
            if let Some(bytes) = self.used(&key) {
                put(&key, &bytes)?;
                mark = mark.rotate_left(7) ^ crate::top_model::mark(&[key.as_bytes(), &bytes]);
            }
            Ok(())
        };
        for texture in crate::viewer::textures_of(&model) {
            add(texture)?;
        }
        // A worn thing's skeleton is in its folder, one above it, or the people's own.
        let above = std::iter::successors(key.rsplit_once('/').map(|(d, _)| d), |d| d.rsplit_once('/').map(|(d, _)| d));
        for folder in above.chain(["meshes/characters/_male"]) {
            add(format!("{folder}/skeleton.nif"))?;
        }
        Ok(mark)
    }

    /// The model or texture `key` with its maps: those of them there are.
    fn group(&self, key: &str) -> Vec<String> {
        if is_model(key) {
            return vec![key.to_string()];
        }
        let base = base(key);
        let stem = base.trim_end_matches(".dds").to_string();
        let near = self.loose.range(stem.clone()..).take_while(|(k, _)| k.starts_with(&stem)).map(|(k, _)| k);
        let mut out: BTreeSet<String> = near.filter(|k| crate::top_model::base(k) == base).cloned().collect();
        out.extend(self.hidden.range(stem.clone()..).take_while(|(k, _)| k.starts_with(&stem)).map(|(k, _)| k).filter(|k| crate::top_model::base(k) == base).cloned());
        out.into_iter().collect()
    }

    fn differs(&self, key: &str) -> bool {
        let using = self.using(key);
        using.split_first().is_some_and(|(first, rest)| rest.iter().any(|i| !same_bytes(&self.path(*first, key), &self.path(*i, key))))
    }

    /// The fight over `key` and its maps, if there is one.
    pub fn fight(&self, key: &str) -> Option<Fight> {
        let base = base(key);
        let hot: Vec<String> = self.group(key).into_iter().filter(|k| self.differs(k)).collect();
        let key = hot.iter().find(|k| **k == base).or(hot.first())?.clone();
        let mods = self.using(&key);
        let words: Vec<String> = mods.iter().map(|&i| format!("{}|{}", self.mods[i].0, std::fs::metadata(self.path(i, &key)).map_or(0, |m| m.len()))).collect();
        let mark = mark(&std::iter::once(key.as_bytes()).chain(words.iter().map(String::as_bytes)).collect::<Vec<_>>());
        Some(Fight { key, mods, mark })
    }

    pub fn fights(&self) -> Vec<Fight> {
        let shared: BTreeSet<String> = self.loose.iter().filter(|(_, m)| m.iter().filter(|&&i| self.on(i)).count() > 1).map(|(k, _)| base(k)).collect();
        shared.iter().filter_map(|k| self.fight(k)).collect()
    }

    /// Whether the game still finds `key` without these mods' loose copies.
    fn supplied(&self, key: &str, without: &[usize]) -> bool {
        self.using(key).iter().any(|i| !without.contains(i)) || self.packed.get(key).into_iter().flatten().any(|&n| self.archives[n].0.is_none_or(|i| self.on(i)))
    }

    fn has(&self, of: &BTreeMap<String, Vec<usize>>, key: &str, i: usize) -> bool {
        of.get(key).is_some_and(|m| m.contains(&i))
    }

    /// The renames that make the game use `copy` for `key`, and its mod's maps with it, whatever
    /// the mod order is. None when nothing is in its way.
    pub fn choose(&self, key: &str, copy: &Copy) -> Result<Vec<Rename>, String> {
        if copy.owner.is_some_and(|i| !self.on(i)) {
            return Err("This mod is off. Turn it on first.".into());
        }
        if let At::Packed(_) = copy.at {
            let first = self.copies(key).into_iter().find(|c| c.live && matches!(c.at, At::Packed(_)));
            if first.as_ref() != Some(copy) {
                return Err("The game uses a copy inside another .bsa archive, and files inside archives can't be hidden.".into());
            }
        }
        // Any loose copy beats an archive's, its own mod's too.
        let own = copy.owner.filter(|_| !matches!(copy.at, At::Packed(_)));
        let over = |k: &str| -> Vec<usize> { self.using(k).into_iter().filter(|&i| Some(i) != own).collect() };
        let beaten = over(key);
        let mut out = Vec::new();
        let mut add = |i: usize, key: &str, hide: bool| out.push(Rename { owner: self.mods[i].0.clone(), key: key.to_string(), hide });
        beaten.iter().for_each(|&i| add(i, key, true));
        if let (At::Hidden, Some(i)) = (copy.at, copy.owner) {
            add(i, key, false);
        }
        for map in self.group(key).iter().filter(|k| *k != key) {
            let back = copy.at == At::Hidden && copy.owner.is_some_and(|i| self.has(&self.hidden, map, i));
            let own = back || copy.owner.is_some_and(|i| copy.at != At::Hidden && self.has(&self.loose, map, i));
            let who: Vec<usize> = over(map).into_iter().filter(|i| own || beaten.contains(i)).collect();
            if back || self.supplied(map, &who) {
                who.iter().for_each(|&i| add(i, map, true));
            }
            if let (true, Some(i)) = (back, copy.owner) {
                add(i, map, false);
            }
        }
        Ok(out)
    }

    /// The renames that hide one mod's copy of `key`, or bring it back, with its maps. A map that
    /// nothing else has stays. The second is true when the game is left without `key`.
    pub fn put_away(&self, key: &str, i: usize, hide: bool) -> (Vec<Rename>, bool) {
        let from = if hide { &self.loose } else { &self.hidden };
        let other = if hide { &self.hidden } else { &self.loose };
        let keys = self.group(key).into_iter().filter(|k| self.has(from, k, i) && !self.has(other, k, i));
        let files = keys.filter(|k| k == key || !hide || self.supplied(k, &[i])).map(|k| Rename { owner: self.mods[i].0.clone(), key: k, hide }).collect();
        (files, hide && !self.using(key).is_empty() && !self.supplied(key, &[i]))
    }

    /// The renames that make mod `winner` win every one of `fights` it is in, or only those that
    /// mod `against` wins now; and how many fights that is.
    pub fn wins_all(&self, fights: &[Fight], winner: usize, against: Option<usize>) -> (Vec<Rename>, usize) {
        let (mut out, mut n) = (BTreeSet::new(), 0);
        for fight in fights.iter().filter(|f| f.mods.contains(&winner) && f.mods[0] != winner && against.is_none_or(|a| f.mods[0] == a)) {
            if let Ok(renames) = self.choose(&fight.key, &Copy { owner: Some(winner), at: At::Loose, live: true }) {
                out.extend(renames);
                n += 1;
            }
        }
        (out.into_iter().collect(), n)
    }

    /// Each mod with hidden models and textures, and how many: whatever hid them. One that has the
    /// same file in use as well keeps that one.
    pub fn hidden_by_mod(&self) -> BTreeMap<usize, usize> {
        let mut out = BTreeMap::new();
        for (key, mods) in &self.hidden {
            for &i in mods.iter().filter(|&&i| !self.has(&self.loose, key, i)) {
                *out.entry(i).or_default() += 1;
            }
        }
        out
    }

    /// The renames that bring back all that is hidden, of one mod or of every one.
    pub fn bring_back(&self, only: Option<usize>) -> Vec<Rename> {
        let all = self.hidden.iter().flat_map(|(key, mods)| mods.iter().map(move |&i| (key, i)));
        all.filter(|(key, i)| only.is_none_or(|o| o == *i) && !self.has(&self.loose, key, *i)).map(|(key, i)| Rename { owner: self.mods[i].0.clone(), key: key.clone(), hide: false }).collect()
    }

    /// Everything that is hidden, by mod and file.
    pub fn hidden_now(&self) -> BTreeSet<(String, String)> {
        self.bring_back(None).into_iter().map(|r| (r.owner, r.key)).collect()
    }

    /// The renames that leave exactly `want` hidden, and how many of those files are not there.
    pub fn towards(&self, want: &BTreeSet<(String, String)>) -> (Vec<Rename>, usize) {
        let now = self.hidden_now();
        let mut out: Vec<Rename> = now.difference(want).map(|(owner, key)| Rename { owner: owner.clone(), key: key.clone(), hide: false }).collect();
        let mut gone = 0;
        for (owner, key) in want.difference(&now) {
            let there = self.mods.iter().position(|(n, _)| n == owner).is_some_and(|i| self.has(&self.loose, key, i) && !self.has(&self.hidden, key, i));
            if there { out.push(Rename { owner: owner.clone(), key: key.clone(), hide: true }) } else { gone += 1 }
        }
        (out, gone)
    }

    /// Does the renames: all of them, or none.
    pub fn apply(&mut self, renames: &[Rename]) -> Result<(), String> {
        let mut ways = Vec::new();
        let mut names = Names::new();
        for r in renames {
            let i = self.mods.iter().position(|(n, _)| *n == r.owner).ok_or_else(|| format!("{} is not in the list any more.", r.owner))?;
            let root = mod_content_root(&self.root.join(&r.owner));
            let (from, to) = if r.hide {
                let plain = as_known(&root, &r.key, &mut names);
                let hidden = with_hidden(&plain);
                (plain, hidden)
            } else {
                let hidden = as_known(&root, &format!("{}{HIDDEN}", r.key), &mut names);
                let plain = without_hidden(&hidden);
                (hidden, plain)
            };
            if !from.is_file() {
                return Err(format!("{} is not there any more. Nothing was changed.", from.display()));
            }
            if to.exists() {
                return Err(format!("{} is there already. Nothing was changed.", to.display()));
            }
            ways.push((i, r, from, to));
        }
        for (n, (_, _, from, to)) in ways.iter().enumerate() {
            if let Err(e) = std::fs::rename(from, to) {
                for (_, _, from, to) in ways[..n].iter().rev() {
                    let _ = std::fs::rename(to, from);
                }
                return Err(format!("{}: {e}. Everything was put back.", from.display()));
            }
        }
        for (i, r, ..) in ways {
            let (from, to) = if r.hide { (&mut self.loose, &mut self.hidden) } else { (&mut self.hidden, &mut self.loose) };
            if let Some(m) = from.get_mut(&r.key) {
                m.retain(|&x| x != i);
            }
            let m = to.entry(r.key.clone()).or_default();
            m.push(i);
            m.sort_unstable();
            m.dedup();
        }
        Ok(())
    }
}

fn with_hidden(plain: &Path) -> PathBuf {
    let mut name = plain.as_os_str().to_os_string();
    name.push(HIDDEN);
    name.into()
}

fn without_hidden(hidden: &Path) -> PathBuf {
    let name = hidden.to_string_lossy();
    PathBuf::from(&name[..name.len().saturating_sub(HIDDEN.len())])
}

/// A number for these words, the same in every version of the launcher (FNV-1a).
fn mark(parts: &[&[u8]]) -> u64 {
    parts.iter().flat_map(|p| p.iter().copied().chain([0])).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// What takes `change` back.
pub fn undo_of(change: &Change) -> Vec<Rename> {
    change.files.iter().rev().map(|r| Rename { hide: !r.hide, ..r.clone() }).collect()
}

/// What was done, and what was undone and can be done again: the last of each is the next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Log {
    pub done: Vec<Change>,
    #[serde(default)]
    pub undone: Vec<Change>,
}

pub fn read_log(home: &Path) -> Log {
    std::fs::read(home.join(LOG)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// A mod got another name: its changes can still be undone.
pub fn mod_renamed(home: &Path, from: &str, to: &str) -> Result<(), String> {
    let mut log = read_log(home);
    let mut any = false;
    for r in log.done.iter_mut().chain(&mut log.undone).flat_map(|c| &mut c.files).filter(|r| r.owner == from) {
        r.owner = to.to_string();
        any = true;
    }
    if any { write_log(home, &log) } else { Ok(()) }
}

pub fn write_log(home: &Path, log: &Log) -> Result<(), String> {
    let path = home.join(LOG);
    let text = serde_json::to_vec_pretty(log).map_err(|e| e.to_string())?;
    // Whole or not at all: it is what an undo goes by.
    let part = home.join(format!("{LOG}.part"));
    std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, &path)).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn kept_of(text: &str) -> HashSet<u64> {
    text.lines().filter_map(|l| u64::from_str_radix(l.trim(), 16).ok()).collect()
}

pub fn kept_text(kept: &HashSet<u64>) -> String {
    let mut lines: Vec<String> = kept.iter().map(|m| format!("{m:016x}\n")).collect();
    lines.sort();
    lines.concat()
}

pub fn read_kept(home: &Path) -> HashSet<u64> {
    kept_of(&std::fs::read_to_string(home.join(KEPT)).unwrap_or_default())
}

pub fn write_kept(home: &Path, kept: &HashSet<u64>) -> Result<(), String> {
    std::fs::write(home.join(KEPT), kept_text(kept)).map_err(|e| e.to_string())
}

/// What is in `folder` (`""` for the top) of the sorted list `all`: the folders, then the files.
pub fn inside(all: &[String], folder: &str) -> (Vec<String>, Vec<String>) {
    let start = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let from = all.partition_point(|k| k.as_str() < start.as_str());
    let (mut folders, mut files): (Vec<String>, Vec<String>) = Default::default();
    for key in all[from..].iter().take_while(|k| k.starts_with(&start)) {
        match key[start.len()..].split_once('/') {
            Some((name, _)) if folders.last().is_none_or(|l| l != name) => folders.push(name.to_string()),
            Some(_) => {}
            None => files.push(key.clone()),
        }
    }
    (folders, files)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    type Files<'a> = &'a [(&'a str, &'a str)];

    /// Mods from the top of the list down, each with its files and what is in them.
    fn made(tag: &str, mods: &[(&str, bool, Files)]) -> (Scratch, Index) {
        let root = std::env::temp_dir().join(format!("nvf-top-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut list = Vec::new();
        for (name, on, files) in mods {
            for (key, text) in *files {
                let path = root.join(name).join(key);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            list.push(ModIn { name: name.to_string(), on: *on, files: files.iter().map(|(k, _)| k.to_string()).collect() });
        }
        let index = Index::new(&root, list, None);
        (Scratch(root), index)
    }

    fn who(index: &Index, key: &str) -> Vec<String> {
        index.copies(key).iter().filter(|c| c.live).map(|c| index.owner_name(c).to_string()).collect()
    }

    fn of(index: &Index, key: &str, name: &str) -> Copy {
        index.copies(key).into_iter().find(|c| index.owner_name(c) == name).unwrap()
    }

    #[test]
    fn the_lowest_mod_that_is_on_wins_and_the_same_file_twice_is_no_fight() {
        let (_s, index) = made("wins", &[("A", true, &[("meshes/x.nif", "a"), ("meshes/same.nif", "s")]), ("B", true, &[("meshes/x.nif", "b"), ("meshes/same.nif", "s")]), ("Off", false, &[("meshes/x.nif", "off")])]);
        assert_eq!(who(&index, "meshes/x.nif"), ["B", "A"]);
        assert_eq!(index.copies("meshes/x.nif").len(), 3);
        let fights = index.fights();
        assert_eq!(fights.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["meshes/x.nif"]);
        assert_eq!(fights[0].mods, [1, 0]);
        assert!(index.choose("meshes/x.nif", &of(&index, "meshes/x.nif", "Off")).is_err());
    }

    #[test]
    fn choosing_hides_what_beats_it_and_undo_brings_it_back() {
        let (s, mut index) = made("choose", &[("A", true, &[("meshes/x.nif", "a")]), ("B", true, &[("meshes/x.nif", "b")]), ("C", true, &[("meshes/x.nif", "c")])]);
        let plan = index.choose("meshes/x.nif", &of(&index, "meshes/x.nif", "A")).unwrap();
        index.apply(&plan).unwrap();
        assert_eq!(who(&index, "meshes/x.nif"), ["A"]);
        assert!(s.0.join("C/meshes/x.nif.hidden").is_file() && !s.0.join("C/meshes/x.nif").exists());
        assert!(index.fights().is_empty());
        assert!(s.0.join("B/meshes/x.nif.hidden").is_file());
        // The winner has nothing in its way now.
        assert!(index.choose("meshes/x.nif", &of(&index, "meshes/x.nif", "A")).unwrap().is_empty());
        // A hidden one can be chosen as well: it comes back, and the one in use goes.
        let plan = index.choose("meshes/x.nif", &of(&index, "meshes/x.nif", "B")).unwrap();
        let rename = |owner: &str, hide: bool| Rename { owner: owner.into(), key: "meshes/x.nif".into(), hide };
        assert_eq!(plan, [rename("A", true), rename("B", false)]);
        let change = Change { when: String::new(), what: String::new(), files: plan };
        index.apply(&change.files).unwrap();
        assert_eq!(who(&index, "meshes/x.nif"), ["B"]);
        index.apply(&undo_of(&change)).unwrap();
        assert_eq!(who(&index, "meshes/x.nif"), ["A"]);
    }

    #[test]
    fn a_textures_maps_go_with_it_unless_nothing_else_has_them() {
        let a: &[(&str, &str)] = &[("textures/w.dds", "a"), ("textures/w_n.dds", "an")];
        let b: &[(&str, &str)] = &[("textures/w.dds", "b"), ("textures/w_n.dds", "bn"), ("textures/w_g.dds", "bg"), ("textures/wall.dds", "bw")];
        let (_s, index) = made("maps", &[("A", true, a), ("B", true, b)]);
        let fight = index.fight("textures/w_n.dds").unwrap();
        assert_eq!((fight.key.as_str(), index.fights().len()), ("textures/w.dds", 1));
        let keys: Vec<String> = index.choose("textures/w.dds", &of(&index, "textures/w.dds", "A")).unwrap().into_iter().map(|r| r.key).collect();
        // The glow map only B has stays, and so does another texture whose name starts the same.
        assert_eq!(keys, ["textures/w.dds", "textures/w_n.dds"]);
    }

    #[test]
    fn a_mod_wins_all_or_only_against_one() {
        let (_s, index) = made("all", &[("A", true, &[("meshes/1.nif", "a"), ("meshes/2.nif", "a")]), ("B", true, &[("meshes/1.nif", "b")]), ("C", true, &[("meshes/2.nif", "c")])]);
        let fights = index.fights();
        assert_eq!(index.wins_all(&fights, 0, None).1, 2);
        let (renames, n) = index.wins_all(&fights, 0, Some(2));
        assert_eq!((n, renames.len(), renames[0].owner.as_str()), (1, 1, "C"));
        assert_eq!(index.wins_all(&fights, 1, None).1, 0);
    }

    #[test]
    fn one_copy_can_be_hidden_and_brought_back() {
        let a: &[(&str, &str)] = &[("textures/w.dds", "a"), ("textures/w_n.dds", "an")];
        let b: &[(&str, &str)] = &[("textures/w.dds", "b"), ("textures/w_n.dds", "bn"), ("textures/w_g.dds", "bg")];
        let (_s, mut index) = made("away", &[("A", true, a), ("B", true, b)]);
        let (files, gone) = index.put_away("textures/w.dds", 1, true);
        assert_eq!((files.len(), gone), (2, false));
        index.apply(&files).unwrap();
        assert_eq!(who(&index, "textures/w.dds"), ["A"]);
        // The last one there is: the game would have none.
        assert!(index.put_away("textures/w.dds", 0, true).1);
        let (files, gone) = index.put_away("textures/w.dds", 1, false);
        index.apply(&files).unwrap();
        assert_eq!((who(&index, "textures/w.dds").len(), gone), (2, false));
    }

    #[test]
    fn all_that_is_hidden_can_be_brought_back() {
        let (_s, mut index) = made("back", &[("A", true, &[("meshes/1.nif.hidden", "a"), ("meshes/2.nif.hidden", "a"), ("meshes/2.nif", "new")]), ("B", true, &[("meshes/1.nif.hidden", "b")])]);
        // The one A has in use as well stays hidden.
        assert_eq!(index.hidden_by_mod(), BTreeMap::from([(0, 1), (1, 1)]));
        assert_eq!(index.bring_back(Some(1)).len(), 1);
        let all = index.bring_back(None);
        index.apply(&all).unwrap();
        assert_eq!(who(&index, "meshes/1.nif"), ["B", "A"]);
        assert!(index.hidden_by_mod().is_empty());
    }

    #[test]
    fn a_set_of_hidden_files_is_reached_from_any_other() {
        let (_s, mut index) = made("towards", &[("A", true, &[("meshes/x.nif", "1"), ("meshes/y.nif", "1")]), ("B", true, &[("meshes/x.nif", "2")])]);
        let set = |all: &[(&str, &str)]| -> BTreeSet<(String, String)> { all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
        let first = set(&[("B", "meshes/x.nif")]);
        let (files, gone) = index.towards(&first);
        assert_eq!((files.len(), gone), (1, 0));
        index.apply(&files).unwrap();
        assert_eq!(index.hidden_now(), first);
        assert!(index.towards(&first).0.is_empty());
        // Another one, with a file and a mod that are not there.
        let (files, gone) = index.towards(&set(&[("A", "meshes/y.nif"), ("A", "meshes/none.nif"), ("Gone", "meshes/x.nif")]));
        assert_eq!((files.len(), gone), (2, 2));
        index.apply(&files).unwrap();
        assert_eq!(index.hidden_now(), set(&[("A", "meshes/y.nif")]));
        index.apply(&index.towards(&BTreeSet::new()).0.clone()).unwrap();
        assert!(index.hidden_now().is_empty());
    }

    #[test]
    fn a_rename_that_cannot_be_done_changes_nothing() {
        let (s, mut index) = made("cannot", &[("A", true, &[("meshes/1.nif", "a"), ("meshes/2.nif", "a")])]);
        std::fs::remove_file(s.0.join("A/meshes/2.nif")).unwrap();
        let hide = |key: &str| Rename { owner: "A".into(), key: key.into(), hide: true };
        assert!(index.apply(&[hide("meshes/1.nif"), hide("meshes/2.nif")]).is_err());
        assert!(s.0.join("A/meshes/1.nif").is_file());
    }

    #[test]
    fn a_rename_keeps_the_letters_of_the_name() {
        let (s, mut index) = made("letters", &[("A", true, &[("meshes/1.nif", "a")])]);
        std::fs::create_dir_all(s.0.join("A/meshes/Guns")).unwrap();
        std::fs::write(s.0.join("A/meshes/Guns/LensN.NIF"), "a").unwrap();
        index.loose.insert("meshes/guns/lensn.nif".into(), vec![0]);
        let hide = Rename { owner: "A".into(), key: "meshes/guns/lensn.nif".into(), hide: true };
        let names = || std::fs::read_dir(s.0.join("A/meshes/Guns")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect::<Vec<_>>();
        index.apply(std::slice::from_ref(&hide)).unwrap();
        assert_eq!(names(), ["LensN.NIF.hidden"]);
        index.apply(&[Rename { hide: false, ..hide }]).unwrap();
        assert_eq!(names(), ["LensN.NIF"]);
    }

    #[test]
    fn a_folder_lists_its_folders_and_files() {
        let all: Vec<String> = ["meshes/a/b/x.nif", "meshes/a/y.nif", "meshes/c.nif", "textures/z.dds"].map(str::to_string).to_vec();
        assert_eq!(inside(&all, ""), (vec!["meshes".into(), "textures".into()], vec![]));
        assert_eq!(inside(&all, "meshes"), (vec!["a".into()], vec!["meshes/c.nif".into()]));
        assert_eq!(inside(&all, "meshes/a").1, ["meshes/a/y.nif"]);
    }

    #[test]
    fn the_log_and_the_kept_ones_read_back() {
        let (s, _) = made("log", &[("A", true, &[("meshes/1.nif", "a")])]);
        let change = |owner: &str| Change { when: "now".into(), what: "A wins".into(), files: vec![Rename { owner: owner.into(), key: "k".into(), hide: true }] };
        let log = Log { done: vec![change("A")], undone: vec![change("B"), change("A")] };
        write_log(&s.0, &log).unwrap();
        assert_eq!(read_log(&s.0), log);
        mod_renamed(&s.0, "A", "A better name").unwrap();
        assert_eq!(read_log(&s.0), Log { done: vec![change("A better name")], undone: vec![change("B"), change("A better name")] });
        let kept = HashSet::from([1, u64::MAX]);
        write_kept(&s.0, &kept).unwrap();
        assert_eq!(read_kept(&s.0), kept);
    }
}
