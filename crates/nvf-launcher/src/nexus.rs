//! Nexus Mods: which file of which mod an archive's name says it is, whether its page has a newer
//! one, and the downloads behind "Mod Manager Download" (`nxm://` links).
//!
//! Looking for updates needs no account: Nexus answers that for anyone (its v2 interface). A
//! download needs the player's own key, which goes to Nexus only and is kept by the system
//! (Windows' Credential Manager), never in the INI, a log or a message.

use crate::news;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// New Vegas in Nexus's addresses, and its number there.
pub(crate) const GAME: &str = "newvegas";
const GAME_ID: u32 = 130;
const ANYONE: &str = "https://api.nexusmods.com/v2/graphql";
const KEYED: &str = "https://api.nexusmods.com/v1";
/// New Vegas's mods.
pub(crate) const MODS_PAGE: &str = "https://www.nexusmods.com/newvegas";
/// The page a player's own key is on.
pub(crate) const KEY_PAGE: &str = "https://www.nexusmods.com/settings/api-keys";
/// How many mods one question asks about.
const AT_ONCE: usize = 40;
/// The most one answer may hold.
const MOST: u64 = 32 * 1024 * 1024;

// ---- Names ----

/// Whether `w` is the day in Nexus's new names: `2026-06-15T20-38Z`.
fn is_day(w: &str) -> bool {
    w.len() > 11 && w.as_bytes()[10] == b'T' && w.is_char_boundary(10) && w[..10].split('-').map(str::len).eq([4, 2, 2])
}

/// A mod's number on Nexus and its version, from the name its download had: Nexus's old form
/// `Name-12345-1-2-1700000000`, or its new one `Name 12345 1.2 2026-06-15T20-38Z R3pdMTpm`.
pub(crate) fn nexus_name(folder: &str) -> Option<(u32, String)> {
    let number = |s: &str| s.trim().parse::<u32>().ok().filter(|n| (10..10_000_000).contains(n) && !s.starts_with('0'));
    let words: Vec<&str> = folder.split(' ').collect();
    if let Some(at) = words.iter().position(|w| is_day(w)) {
        // The version may be missing.
        let id = |i: usize| at.checked_sub(i).and_then(|i| number(words[i]));
        return id(2).map(|n| (n, words[at - 1].to_string())).or_else(|| id(1).map(|n| (n, String::new())));
    }
    let parts: Vec<&str> = folder.split('-').collect();
    let last = parts.last()?.trim();
    let stamped = last.len() >= 9 && last.bytes().all(|b| b.is_ascii_digit());
    let end = if stamped { parts.len() - 1 } else { parts.len() };
    // A name can hold a small number of its own ("Fallout-3-..."): one of four digits or more first.
    let find = |least: usize| (1..end).find(|&i| parts[i].trim().len() >= least && number(parts[i]).is_some());
    let at = find(4).or_else(|| find(2))?;
    // Without a time after it, only a number with a version after it is Nexus's.
    if !stamped && at + 1 >= end {
        return None;
    }
    // The version ends where the parts stop beginning with a figure.
    let version: Vec<&str> = parts[at + 1..end].iter().map(|p| p.trim()).take_while(|p| p.starts_with(|c: char| c.is_ascii_digit() || matches!(c, 'v' | 'V'))).collect();
    Some((number(parts[at])?, version.join(".")))
}

/// A mod's name without what Nexus put after it: the number, the version and the time.
pub(crate) fn short_name(folder: &str) -> &str {
    let Some((id, _)) = nexus_name(folder) else { return folder };
    let id = id.to_string();
    let cut = folder.match_indices(&id).map(|(i, _)| i).find(|&i| {
        let after = folder[i + id.len()..].chars().next();
        folder[..i].ends_with([' ', '-']) && after.is_none_or(|c| matches!(c, ' ' | '-'))
    });
    let short = cut.map_or(folder, |i| folder[..i].trim_end_matches([' ', '-']));
    if short.is_empty() { folder } else { short }
}

/// Words from a page as a folder's name: without what a folder can't have in it, and not too long.
fn folder_words(text: &str) -> String {
    let kept: String = text.chars().filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '?' | '*')).map(|c| if matches!(c, '/' | '\\' | '|') { '-' } else { c }).collect();
    let mut out = String::new();
    for word in kept.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if out.len() + 1 + word.len() > 100 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out.trim_matches([' ', '.', '-']).to_string()
}

/// What an archive's name says of the file on Nexus it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Named {
    pub mod_id: u32,
    pub version: String,
    short: String,
    /// When it was put up, in seconds, and whether that is to the second (the new names have
    /// the minute only).
    when: Option<(i64, bool)>,
    /// The new names' last word: the file's own mark on Nexus.
    mark: Option<String>,
}

pub(crate) fn named(stem: &str) -> Option<Named> {
    let (mod_id, version) = nexus_name(stem)?;
    let words: Vec<&str> = stem.split(' ').collect();
    let (when, mark) = match words.iter().position(|w| is_day(w)) {
        Some(at) => (minute(words[at]).map(|t| (t, false)), words.get(at + 1).filter(|w| w.len() >= 6 && w.bytes().all(|b| b.is_ascii_alphanumeric())).map(|w| w.to_string())),
        None => (stem.rsplit('-').next().map(str::trim).filter(|s| s.len() >= 9).and_then(|s| s.parse().ok()).map(|t| (t, true)), None),
    };
    Some(Named { mod_id, version, short: short_name(stem).to_string(), when, mark })
}

impl Named {
    /// A mod the player gave the number of: which file it is, nobody has said.
    pub fn by_number(mod_id: u32, folder: &str) -> Self {
        Self { mod_id, version: String::new(), short: folder.to_string(), when: None, mark: None }
    }
}

/// A mod's number as the player gives it: the number, or the address of its New Vegas page.
pub(crate) fn mod_number(typed: &str) -> Option<u32> {
    let typed = typed.trim();
    let number = |s: &str| s.parse::<u32>().ok().filter(|n| (1..10_000_000).contains(n));
    if typed.bytes().all(|b| b.is_ascii_digit()) {
        return number(typed);
    }
    let path = typed.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let parts: Vec<&str> = path.trim_start_matches("https://").trim_start_matches("http://").split('/').collect();
    let at = parts.iter().position(|p| *p == "mods").filter(|&at| at > 1 && parts[at - 1] == GAME)?;
    number(parts.get(at + 1).filter(|_| matches!(parts[0], "nexusmods.com" | "www.nexusmods.com"))?)
}

/// `2026-06-15T20-38Z` in seconds since 1970.
fn minute(word: &str) -> Option<i64> {
    let (day, time) = word.trim_end_matches('Z').split_once('T')?;
    let mut day = day.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m, d) = (day.next()??, day.next()??, day.next()??);
    let mut time = time.split('-').map(|n| n.parse::<i64>().ok());
    let (h, min) = (time.next()??, time.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(0..24).contains(&h) || !(0..60).contains(&min) {
        return None;
    }
    // Days from the civil date: the year starts in March, so the leap day is its last.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some(days * 86_400 + h * 3_600 + min * 60)
}

// ---- Updates ----

/// One file of a mod's page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct NexusFile {
    pub file_id: u64,
    /// The file's mark in the new names.
    sqid: Option<String>,
    /// The files that are versions of one another share it.
    group_id: Option<u64>,
    pub name: String,
    pub version: String,
    pub date: i64,
    category: String,
}

impl NexusFile {
    /// Still offered on the page, not an old version, archived or removed.
    fn live(&self) -> bool {
        matches!(self.category.as_str(), "MAIN" | "UPDATE" | "OPTIONAL" | "MISCELLANEOUS")
    }
}

/// What Nexus says of one mod.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Page {
    pub name: String,
    pub author: String,
    pub uploader: String,
    pub version: String,
    pub files: Vec<NexusFile>,
}

/// What the page has for a file you have.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum News {
    Newest,
    Update(NexusFile),
    /// Its file is no longer offered, and none on the page is clearly the next version of it.
    Look,
}

impl Page {
    /// The file `have` is.
    fn find(&self, have: &Named) -> Option<&NexusFile> {
        if let Some(f) = have.mark.as_ref().and_then(|m| self.files.iter().find(|f| f.sqid.as_ref() == Some(m))) {
            return Some(f);
        }
        if let Some((when, _)) = have.when {
            // The time in a name can be seconds off the page's.
            return self.files.iter().filter(|f| (f.date - when).abs() < 120).min_by_key(|f| (f.date - when).abs());
        }
        self.files.iter().find(|f| f.version == have.version && f.name.eq_ignore_ascii_case(&have.short))
    }

    /// The newest file still offered that is a later version of `mine`: of its own group, or, when
    /// `mine` is retired, by its name (authors often put a new version up as a new file).
    fn next(&self, mine: &NexusFile) -> Option<&NexusFile> {
        let later = |f: &&NexusFile| f.live() && f.date > mine.date;
        let group = self.files.iter().filter(later).filter(|f| f.group_id.is_some() && f.group_id == mine.group_id).max_by_key(|f| f.date);
        group.or_else(|| self.files.iter().filter(later).filter(|f| !mine.live() && f.name.eq_ignore_ascii_case(&mine.name)).max_by_key(|f| f.date))
    }

    /// `None`: the page does not have this file at all, so nothing can be said.
    pub fn news(&self, have: &Named) -> Option<News> {
        let mine = self.find(have)?;
        Some(match self.next(mine) {
            Some(f) => News::Update(f.clone()),
            None if mine.live() => News::Newest,
            None => News::Look,
        })
    }

    /// Whether `have` is the mod itself, not an extra from its page.
    fn is_main(&self, have: &Named) -> bool {
        self.find(have).is_none_or(|f| !matches!(f.category.as_str(), "UPDATE" | "OPTIONAL" | "MISCELLANEOUS"))
    }

    /// The name for the folder `have` is in: the mod's, or, for an extra or one of several files
    /// from the page (`alone` false), with the file's own name after it.
    pub fn title(&self, have: &Named, alone: bool) -> Option<String> {
        let name = folder_words(&self.name);
        if name.is_empty() {
            return None;
        }
        if alone && self.is_main(have) {
            return Some(name);
        }
        let file = folder_words(self.find(have).map_or(&have.short, |f| &f.name));
        let holds = |a: &str, b: &str| a.to_lowercase().contains(&b.to_lowercase());
        Some(if file.is_empty() { name } else if holds(&file, &name) { file } else { folder_words(&format!("{name} - {file}")) })
    }

    /// Whether `new` is another version of the file `old` is, so it should take its place.
    pub fn same_line(&self, old: &Named, new: &Named) -> bool {
        let (Some(a), Some(b)) = (self.find(old), self.find(new)) else { return false };
        a.group_id.is_some() && a.group_id == b.group_id || a.name.eq_ignore_ascii_case(&b.name)
    }
}

/// Whether two archives look like versions of one file, by their names alone.
pub(crate) fn same_name(old: &Named, new: &Named) -> bool {
    old.mod_id == new.mod_id && old.short.eq_ignore_ascii_case(&new.short)
}

/// What the last look at Nexus found, kept in `nexus.json` in the home.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Known {
    /// When, as the backups are stamped.
    pub checked: String,
    pub pages: BTreeMap<u32, Page>,
    /// Updates the player does not want, by the mod's name in lower case: the file's number.
    pub skipped: BTreeMap<String, u64>,
}

pub(crate) const KNOWN: &str = "nexus.json";

impl Known {
    pub fn read(home: &Path) -> Self {
        std::fs::read(home.join(KNOWN)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn write(&self, home: &Path) -> Result<(), String> {
        let path = home.join(KNOWN);
        let text = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        fnv_install::write_whole(&path, &text).map_err(|e| format!("{}: {e}", path.display()))
    }
}

fn question(ids: &[u32]) -> String {
    let one = |id: &u32| format!("m{id}:modFiles(modId:\"{id}\",gameId:\"{GAME_ID}\"){{fileId sqid groupId name version date category}}");
    let mods: Vec<String> = ids.iter().map(|id| format!("{{gameDomain:\"{GAME}\",modId:{id}}}")).collect();
    format!("{{mods:legacyModsByDomain(ids:[{}],count:{}){{nodes{{modId name version author uploader{{name}}}}}}{}}}", mods.join(","), ids.len(), ids.iter().map(one).collect::<String>())
}

/// The pages in one answer. A mod Nexus does not know is left out.
fn answer(text: &[u8], ids: &[u32]) -> Result<Vec<(u32, Page)>, String> {
    let mut v: serde_json::Value = serde_json::from_slice(text).map_err(|e| format!("Nexus's answer could not be read: {e}"))?;
    let data = v.get_mut("data").filter(|d| d.is_object()).ok_or("Nexus did not answer the question. Try again later.")?;
    let words = |v: &serde_json::Value, key: &str| v.get(key).and_then(|v| v.as_str()).unwrap_or_default().trim().to_string();
    let mut out = Vec::new();
    for &id in ids {
        let files: Vec<NexusFile> = data.get_mut(format!("m{id}")).map(serde_json::Value::take).and_then(|f| serde_json::from_value(f).ok()).unwrap_or_default();
        let about = data.get("mods").and_then(|m| m.get("nodes")).and_then(|n| n.as_array()).and_then(|n| n.iter().find(|m| m.get("modId").and_then(serde_json::Value::as_u64) == Some(u64::from(id))));
        if files.is_empty() && about.is_none() {
            continue;
        }
        let about = about.unwrap_or(&serde_json::Value::Null);
        out.push((id, Page { name: words(about, "name"), author: words(about, "author"), uploader: about.get("uploader").map(|u| words(u, "name")).unwrap_or_default(), version: words(about, "version"), files }));
    }
    Ok(out)
}

/// Asks Nexus about `ids`, a few dozen at a time.
pub(crate) fn look(ids: &[u32]) -> Result<BTreeMap<u32, Page>, String> {
    let agent = news::agent();
    let mut out = BTreeMap::new();
    for part in ids.chunks(AT_ONCE) {
        let body = serde_json::json!({ "query": question(part) }).to_string();
        let mut r = ask(agent.post(ANYONE)).header("Content-Type", "application/json").send(body.as_bytes()).map_err(|e| why(&e))?;
        let text = r.body_mut().with_config().limit(MOST).read_to_vec().map_err(|e| why(&e))?;
        out.extend(answer(&text, part)?);
    }
    Ok(out)
}

/// Who is asking, as Nexus's rules want every program to say.
fn ask<B>(r: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
    r.header("Application-Name", "NVForever Launcher").header("Application-Version", env!("CARGO_PKG_VERSION"))
}

/// An error in the player's words. Never the address: a link's has a key in it.
fn why(e: &ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(401) => "Nexus doesn't know this key. Connect again with a new one.".into(),
        ureq::Error::StatusCode(403) => "Nexus refused it. Its links only work for a short time: press Mod Manager Download on the page again.".into(),
        ureq::Error::StatusCode(404 | 410) => "Nexus no longer has this file, or the link has run out.".into(),
        ureq::Error::StatusCode(429) => "Too many questions to Nexus for now. Try again in an hour.".into(),
        ureq::Error::StatusCode(code) => format!("Nexus answered with error {code}. Try again later."),
        ureq::Error::Io(e) => format!("The connection to Nexus was lost: {e}"),
        ureq::Error::HostNotFound => "Nexus could not be found. Check your internet connection.".into(),
        ureq::Error::Timeout(_) => "Nexus took too long to answer. Try again later.".into(),
        _ => "Nexus could not be reached. Try again later.".into(),
    }
}

// ---- The player's key ----

/// Who a key belongs to.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct Account {
    pub name: String,
    #[serde(default)]
    pub is_premium: bool,
}

pub(crate) fn account(key: &str) -> Result<Account, String> {
    keyed("/users/validate.json", key)
}

/// A key as pasted, or why it is none: never in the message.
pub(crate) fn clean_key(typed: &str) -> Result<String, &'static str> {
    let key: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
    if key.len() < 16 || key.len() > 1024 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("That isn't a key. Copy the whole Personal API Key from the page.");
    }
    Ok(key)
}

fn keyed<T: serde::de::DeserializeOwned>(path: &str, key: &str) -> Result<T, String> {
    let mut r = ask(news::agent().get(format!("{KEYED}{path}"))).header("apikey", key).header("Accept", "application/json").call().map_err(|e| why(&e))?;
    let text = r.body_mut().with_config().limit(MOST).read_to_vec().map_err(|e| why(&e))?;
    serde_json::from_slice(&text).map_err(|_| "Nexus's answer could not be read.".to_string())
}

/// Where the system keeps the key.
pub(crate) const KEPT_BY: &str = if cfg!(windows) { "Windows keeps it for your account, in its Credential Manager." } else { "It is kept in a file only your account can read." };

#[cfg(windows)]
pub(crate) mod keep {
    use windows_sys::Win32::Security::Credentials::*;

    const NAME: &str = "NVForever Launcher/Nexus";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    #[allow(unsafe_code)]
    pub(crate) fn read(_: &std::path::Path) -> Option<String> {
        let name = wide(NAME);
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY:
        // Sound: the name is terminated and lives through the call. A success gives one
        // credential whose blob has CredentialBlobSize bytes; it is copied before the one free.
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 || found.is_null() {
                return None;
            }
            let blob = if (*found).CredentialBlob.is_null() { Vec::new() } else { std::slice::from_raw_parts((*found).CredentialBlob, (*found).CredentialBlobSize as usize).to_vec() };
            CredFree(found.cast());
            String::from_utf8(blob).ok().filter(|s| !s.is_empty())
        }
    }

    #[allow(unsafe_code)]
    pub(crate) fn write(_: &std::path::Path, key: &str) -> Result<(), String> {
        let (mut name, mut blob) = (wide(NAME), key.as_bytes().to_vec());
        let size = u32::try_from(blob.len()).map_err(|e| e.to_string())?;
        // SAFETY:
        // Sound: CREDENTIALW is plain data for which zero is valid, and every pointer set in it
        // is to a buffer that lives through the call.
        let ok = unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC;
            c.TargetName = name.as_mut_ptr();
            c.CredentialBlobSize = size;
            c.CredentialBlob = blob.as_mut_ptr();
            c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&c, 0) != 0
        };
        if ok { Ok(()) } else { Err(format!("Windows did not keep the key: {}", std::io::Error::last_os_error())) }
    }

    #[allow(unsafe_code)]
    pub(crate) fn forget(_: &std::path::Path) {
        let name = wide(NAME);
        // SAFETY:
        // Sound: the name is terminated and lives through the call.
        unsafe {
            CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

#[cfg(not(windows))]
pub(crate) mod keep {
    use std::path::Path;

    const FILE: &str = "nexus-key";

    pub(crate) fn read(home: &Path) -> Option<String> {
        std::fs::read_to_string(home.join(FILE)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }

    pub(crate) fn write(home: &Path, key: &str) -> Result<(), String> {
        use std::io::Write;
        let path = home.join(FILE);
        // Made anew, so an older file's wider permissions are not kept.
        let _ = std::fs::remove_file(&path);
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        open.open(&path).and_then(|mut f| f.write_all(key.as_bytes())).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub(crate) fn forget(home: &Path) {
        let _ = std::fs::remove_file(home.join(FILE));
    }
}

// ---- Links and downloads ----

/// What "Mod Manager Download" hands over: `nxm://newvegas/mods/1/files/2?key=..&expires=..`.
/// No `Debug`: it holds a key.
#[derive(Clone, PartialEq)]
pub(crate) struct Link {
    pub game: String,
    pub mod_id: u32,
    pub file_id: u64,
    /// The link's own key and when it runs out. A Premium account downloads without.
    pass: Option<(String, String)>,
}

impl Link {
    pub fn read(text: &str) -> Result<Self, &'static str> {
        const BAD: &str = "That isn't a Nexus download link.";
        let text = text.trim().trim_matches('"');
        // Only what such a link is made of: it may be handed to another program.
        if text.len() > 500 || !text.bytes().all(|b| b.is_ascii_alphanumeric() || b":/?&=._-%+".contains(&b)) {
            return Err(BAD);
        }
        let rest = text.get(..6).filter(|s| s.eq_ignore_ascii_case("nxm://")).map(|_| &text[6..]).ok_or(BAD)?;
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        if parts.get(1) == Some(&"collections") {
            return Err("That link is for a collection. The launcher downloads single files.");
        }
        let [game, "mods", mod_id, "files", file_id] = parts[..] else { return Err(BAD) };
        let of = |name: &str| query.split('&').find_map(|p| p.split_once('=').filter(|(k, _)| *k == name)).map(|(_, v)| v.to_string()).filter(|v| !v.is_empty());
        Ok(Self { game: game.to_ascii_lowercase(), mod_id: mod_id.parse().map_err(|_| BAD)?, file_id: file_id.parse().map_err(|_| BAD)?, pass: of("key").zip(of("expires")) })
    }

    /// A file asked for by its number, which only a Premium account may download.
    pub fn direct(mod_id: u32, file_id: u64) -> Self {
        Self { game: GAME.into(), mod_id, file_id, pass: None }
    }
}

/// The page that downloads this very file with a manager.
pub(crate) fn file_page(mod_id: u32, file_id: u64) -> String {
    format!("{}?tab=files&file_id={file_id}&nmm=1", mod_page(mod_id))
}

pub(crate) fn mod_page(mod_id: u32) -> String {
    format!("https://www.nexusmods.com/{GAME}/mods/{mod_id}")
}

/// Whether `url` is an https address of Nexus's own servers: a download goes nowhere else.
fn of_nexus(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else { return false };
    let host = uri.host().unwrap_or_default().to_ascii_lowercase();
    uri.scheme_str() == Some("https") && ["nexusmods.com", "nexus-cdn.com"].iter().any(|own| host == *own || host.strip_suffix(own).is_some_and(|h| h.ends_with('.')))
}

fn unescape(text: &str) -> String {
    let b = text.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(a), Some(c)) => {
                out.push((a * 16 + c) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `text` as one file's name with an archive's ending, or nothing: never a path.
fn file_name(text: &str) -> Option<String> {
    let name: String = text.rsplit(['/', '\\']).next()?.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let name = name.trim().trim_end_matches('.').to_string();
    let ending = name.rsplit_once('.').map(|(stem, e)| (stem.trim().is_empty(), e.to_ascii_lowercase()))?;
    (!ending.0 && name.len() < 200 && matches!(ending.1.as_str(), "zip" | "7z" | "rar" | "fomod" | "tar" | "gz")).then_some(name)
}

/// The name a download gets: the first of `offers` that says which file on Nexus it is, else
/// the first that is a name at all.
fn pick_name(offers: &[&str], link: &Link) -> String {
    let names: Vec<String> = offers.iter().filter_map(|o| file_name(o)).collect();
    let says = |n: &&String| n.rsplit_once('.').and_then(|(stem, _)| nexus_name(stem)).is_some_and(|(id, _)| id == link.mod_id);
    names.iter().find(says).or(names.first()).cloned().unwrap_or_else(|| format!("Nexus {}-{}.7z", link.mod_id, link.file_id))
}

/// A download on its thread, as the page follows it.
#[derive(Default)]
pub(crate) struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub stop: AtomicBool,
    pub name: std::sync::Mutex<String>,
}

pub(crate) const STOPPED: &str = "Stopped.";

/// Downloads `link`'s file into `dir`, through a `.part` file (`part` makes its name) that is
/// renamed when it is whole. Gives the archive.
pub(crate) fn download(link: &Link, key: &str, dir: &Path, part: impl Fn(&Path) -> PathBuf, p: &Progress) -> Result<PathBuf, String> {
    #[derive(Deserialize)]
    struct About {
        #[serde(default)]
        name: String,
        #[serde(default)]
        file_name: String,
    }
    #[derive(Deserialize)]
    struct From {
        #[serde(rename = "URI")]
        uri: String,
    }
    let base = format!("/games/{}/mods/{}/files/{}", link.game, link.mod_id, link.file_id);
    let about: About = keyed(&format!("{base}.json"), key)?;
    say(p, &about.name);
    let pass = link.pass.as_ref().map(|(k, e)| format!("?key={k}&expires={e}")).unwrap_or_default();
    let from: Vec<From> = keyed(&format!("{base}/download_link.json{pass}"), key)?;
    let from = from.first().ok_or("Nexus did not say where to download it from.")?.uri.replace(' ', "%20");
    if !of_nexus(&from) {
        return Err("Nexus's answer pointed somewhere that isn't Nexus, so nothing was downloaded.".into());
    }
    fetch(&from, &about.file_name, link, dir, part, p)
}

fn say(p: &Progress, name: &str) {
    if let Ok(mut n) = p.name.lock() {
        *n = name.to_string();
    }
}

fn fetch(url: &str, file: &str, link: &Link, dir: &Path, part: impl Fn(&Path) -> PathBuf, p: &Progress) -> Result<PathBuf, String> {
    use std::io::{Read, Write};
    let agent = news::download_agent();
    let mut at = url.to_string();
    // Sent on to another place: only while that is Nexus's too.
    let mut r = loop {
        let r = agent.get(&at).config().max_redirects(0).max_redirects_will_error(false).build().call().map_err(|e| why(&e))?;
        let to = r.headers().get("location").and_then(|v| v.to_str().ok()).filter(|_| r.status().is_redirection());
        match to {
            Some(to) if of_nexus(to) && to != at => at = to.to_string(),
            Some(_) => return Err("Nexus sent the download on to somewhere that isn't Nexus, so nothing was downloaded.".into()),
            None => break r,
        }
    };
    if !r.status().is_success() {
        return Err(format!("Nexus answered with {}. Try again later.", r.status().as_u16()));
    }
    let head = r.headers().get("content-disposition").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let head = head.split(';').find_map(|s| s.trim().strip_prefix("filename=")).unwrap_or_default().trim_matches('"').to_string();
    let path = unescape(at.split('?').next().unwrap_or_default());
    let name = pick_name(&[&unescape(&head), file, &path], link);
    say(p, &name);
    let dest = dir.join(&name);
    let total = r.body().content_length().unwrap_or(0);
    p.total.store(total, Ordering::Relaxed);
    if total > 0 && dest.metadata().is_ok_and(|m| m.len() == total) {
        return Ok(dest);
    }
    let io = |e: std::io::Error| format!("{name}: {e}");
    std::fs::create_dir_all(dir).map_err(io)?;
    let tmp = part(&dest);
    let mut body = r.body_mut().as_reader();
    let wrote = (|| -> Result<(), String> {
        let mut to = std::fs::File::create(&tmp).map_err(io)?;
        let mut buf = vec![0u8; 1 << 18];
        loop {
            if p.stop.load(Ordering::Relaxed) {
                return Err(STOPPED.into());
            }
            let n = match body.read(&mut buf) {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return Err("The connection to Nexus was lost. Try again.".into()),
            };
            if n == 0 {
                break;
            }
            to.write_all(&buf[..n]).map_err(io)?;
            p.done.fetch_add(n as u64, Ordering::Relaxed);
        }
        if total > 0 && p.done.load(Ordering::Relaxed) != total {
            return Err("The download ended early. Try again.".into());
        }
        to.sync_all().map_err(io)
    })();
    wrote.and_then(|()| std::fs::rename(&tmp, &dest).map_err(io)).map(|()| dest).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A program's command line from the registry, with `"%1"` as `link`: the program and its words.
/// `link` has been read as one ([`Link::read`]), so it has no quotes or spaces.
pub(crate) fn command_for(command: &str, link: &str) -> Option<(PathBuf, Vec<String>)> {
    let mut words: Vec<String> = Vec::new();
    let (mut word, mut quoted, mut any) = (String::new(), false, false);
    for c in command.trim().chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                any = false;
            }
            c => word.push(c),
        }
    }
    if any || !word.is_empty() {
        words.push(word);
    }
    let mut words = words.into_iter();
    let program = words.next().filter(|w| !w.is_empty())?;
    Some((PathBuf::from(program), words.map(|w| w.replace("%1", link)).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: u64, group: u64, name: &str, version: &str, date: i64, category: &str) -> NexusFile {
        NexusFile { file_id: id, sqid: Some(format!("mark{id}xx")), group_id: Some(group), name: name.into(), version: version.into(), date, category: category.into() }
    }

    #[test]
    fn a_name_says_which_file_it_is() {
        let old = named("Enhanced Movement-85459-1-43-1712500000").unwrap();
        assert_eq!((old.mod_id, old.version.as_str(), old.short.as_str(), old.when), (85459, "1.43", "Enhanced Movement", Some((1_712_500_000, true))));
        let new = named("3D Trash 92592 1.13 2026-09-11T16-28Z Sc4BPhiz").unwrap();
        assert_eq!((new.mod_id, new.when, new.mark.as_deref()), (92592, Some((1_789_144_080, false)), Some("Sc4BPhiz")));
        assert_eq!(minute("1970-01-01T00-01Z"), Some(60));
        assert_eq!(minute("2024-02-29T00-00Z"), Some(1_709_164_800));
        assert_eq!(minute("2024-13-01T00-00Z"), None);
        assert_eq!(named("My own mod"), None);
    }

    #[test]
    fn an_update_is_the_newest_later_file_of_its_line() {
        let page = Page { files: vec![
            file(1, 7, "Gun", "1.0", 1_700_000_000, "ARCHIVED"),
            file(2, 7, "Gun", "1.1", 1_700_100_000, "OLD_VERSION"),
            file(3, 7, "Gun", "1.2", 1_700_200_000, "MAIN"),
            file(4, 8, "Gun - Patch", "1.0", 1_700_300_000, "OPTIONAL"),
            file(5, 9, "Loose end", "1", 1_700_000_500, "ARCHIVED"),
            file(6, 10, "Renamed", "1", 1_700_000_900, "ARCHIVED"),
            file(7, 11, "renamed", "2", 1_700_400_000, "MAIN"),
        ], ..Page::default() };
        let at = |t: i64| page.news(&named(&format!("Gun-12345-1-0-{t}")).unwrap());
        let version = |n: Option<News>| match n { Some(News::Update(f)) => f.version, other => format!("{other:?}") };
        assert_eq!(version(at(1_700_000_000)), "1.2");
        assert_eq!(version(at(1_700_100_003)), "1.2", "a few seconds off is the same file");
        assert_eq!(at(1_700_200_000), Some(News::Newest));
        assert_eq!(at(1_700_300_000), Some(News::Newest), "a patch is not an update of the mod, nor the other way round");
        assert_eq!(at(1_700_000_500), Some(News::Look));
        assert_eq!(version(at(1_700_000_900)), "2", "put up as a new file under the same name");
        assert_eq!(at(1_600_000_000), None, "not on the page: nothing is said");
        // By its mark, whatever the minute says.
        assert_eq!(version(page.news(&named("Gun 12345 1.0 2020-01-01T00-00Z mark1xx").unwrap())), "1.2");
        assert!(page.same_line(&named("Gun-12345-1-0-1700000000").unwrap(), &named("Gun-12345-1-2-1700200000").unwrap()));
        assert!(!page.same_line(&named("Gun-12345-1-2-1700200000").unwrap(), &named("Gun - Patch-12345-1-0-1700300000").unwrap()));
    }

    #[test]
    fn a_mod_gets_its_pages_name_and_an_extra_its_own_too() {
        let mut extra = file(2, 2, "Fast travel patch", "1.0", 1_700_000_500, "OPTIONAL");
        let mut page = Page { name: "Better  Roads: The \"Long\" 15/95.".into(), files: vec![file(1, 1, "Main file", "1.0", 1_700_000_000, "MAIN"), extra.clone()], ..Default::default() };
        let main = named("Main file-81641-1-0-1700000000").unwrap();
        let patch = named("Fast travel patch-81641-1-0-1700000500").unwrap();
        assert_eq!(page.title(&main, true).as_deref(), Some("Better Roads The Long 15-95"));
        assert_eq!(page.title(&main, false).as_deref(), Some("Better Roads The Long 15-95 - Main file"));
        // An extra never takes the mod's own name, even on its own.
        assert_eq!(page.title(&patch, true).as_deref(), Some("Better Roads The Long 15-95 - Fast travel patch"));
        // A file that already says whose it is.
        extra.name = "Better Roads The Long 15-95 HD".into();
        page.files[1] = extra;
        assert_eq!(page.title(&patch, true).as_deref(), Some("Better Roads The Long 15-95 HD"));
        page.name = "...".into();
        assert_eq!(page.title(&main, true), None);
        assert!(folder_words(&"word ".repeat(80)).len() <= 100);
    }

    #[test]
    fn a_number_is_read_from_what_the_player_gives() {
        for good in ["81641", " 81641 ", "https://www.nexusmods.com/newvegas/mods/81641", "nexusmods.com/newvegas/mods/81641?tab=files", "https://www.nexusmods.com/games/newvegas/mods/81641#x"] {
            assert_eq!(mod_number(good), Some(81641), "{good}");
        }
        for bad in ["", "0", "99999999999", "B42 Optics", "https://evil.net/newvegas/mods/81641", "https://www.nexusmods.com/newvegas/mods/", "https://www.nexusmods.com/newvegas", "https://www.nexusmods.com/mods/5", "https://www.nexusmods.com/fallout3/mods/81641"] {
            assert_eq!(mod_number(bad), None, "{bad}");
        }
        // Only the number is known, so nothing is said of updates, but it gets the page's name.
        let page = Page { name: "Iron Lamps".into(), files: vec![file(1, 1, "Main file", "1.0", 1_700_000_000, "MAIN")], ..Default::default() };
        let have = Named::by_number(5, "lamps");
        assert_eq!((page.news(&have), page.title(&have, true).as_deref()), (None, Some("Iron Lamps")));
        assert_eq!(page.title(&have, false).as_deref(), Some("Iron Lamps - lamps"));
    }

    #[test]
    fn an_answer_is_read_and_an_unknown_mod_left_out() {
        let text = br#"{"data":{"mods":{"nodes":[{"modId":5,"name":"A","version":"2","author":"Ann","uploader":{"name":"Bob"}}]},
            "m5":[{"fileId":9,"sqid":"abc","groupId":3,"name":"A","version":"2","date":100,"category":"MAIN"}],"m6":[]}}"#;
        let pages = answer(text, &[5, 6]).unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!((pages[0].0, pages[0].1.author.as_str(), pages[0].1.uploader.as_str(), pages[0].1.files[0].file_id), (5, "Ann", "Bob", 9));
        assert!(answer(b"{\"errors\":[]}", &[5]).is_err());
        assert!(question(&[5, 6]).contains("m6:modFiles(modId:\"6\",gameId:\"130\")"));
    }

    #[test]
    fn only_a_download_link_is_read_as_one() {
        let ok = Link::read("nxm://NewVegas/mods/85459/files/1000123?key=aB_c-d&expires=1700000000&user_id=5").ok().unwrap();
        assert_eq!((ok.game.as_str(), ok.mod_id, ok.file_id), (GAME, 85459, 1_000_123));
        assert!(ok.pass == Some(("aB_c-d".into(), "1700000000".into())));
        for bad in ["", "https://nexusmods.com/newvegas/mods/1", "nxm://newvegas/mods/x/files/1", "nxm://newvegas/mods/1", "nxm://a/mods/1/files/2 --run", "nxm://a/mods/1/files/2?key=\"x\"", "nxm://a/collections/b/revisions/1"] {
            assert!(Link::read(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_download_comes_from_nexus_and_is_a_file_not_a_path() {
        assert!(of_nexus("https://cf-files.nexusmods.com/cdn/130/1/a.7z?md5=x"));
        assert!(of_nexus("https://amsterdam.nexus-cdn.com/a.7z"));
        for bad in ["http://cf-files.nexusmods.com/a.7z", "https://nexusmods.com.evil.net/a.7z", "https://evilnexusmods.com/a.7z", "https://evil.net/nexusmods.com/a.7z", "file:///c:/a.7z"] {
            assert!(!of_nexus(bad), "{bad}");
        }
        assert_eq!(file_name("..\\..\\windows/evil.7z").as_deref(), Some("evil.7z"));
        assert_eq!((file_name("setup.exe"), file_name(".."), file_name(".7z")), (None, None, None));
        let link = Link::direct(85459, 7);
        assert_eq!(pick_name(&["", "fb/ee/fbee741c", "/130/Enhanced Movement-85459-1-43-1712500000.7z"], &link), "Enhanced Movement-85459-1-43-1712500000.7z");
        assert_eq!(pick_name(&[], &link), "Nexus 85459-7.7z");
        assert_eq!(unescape("a%20b%zz"), "a b%zz");
    }

    /// The whole of a download but Nexus: a server of the test's own on this machine.
    #[test]
    fn a_download_arrives_whole_or_not_at_all() {
        use std::io::{Read, Write};
        let dir = std::env::temp_dir().join(format!("nvf-nexus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let serve = |head: &'static str, body: &'static [u8]| {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let at = l.local_addr().unwrap();
            std::thread::spawn(move || {
                let (mut s, _) = l.accept().unwrap();
                let _ = s.read(&mut [0; 2048]);
                let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(body));
            });
            format!("http://{at}/cdn/Gun-12345-1-0-1700000000.7z?md5=x")
        };
        let part = |p: &Path| p.with_extension("part");
        let link = Link::direct(12345, 1);
        let p = Progress::default();
        let got = fetch(&serve("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n", b"hello"), "", &link, &dir, part, &p).unwrap();
        assert_eq!((got.file_name().unwrap().to_str().unwrap(), std::fs::read(&got).unwrap().as_slice()), ("Gun-12345-1-0-1700000000.7z", &b"hello"[..]));
        assert_eq!((p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed)), (5, 5));
        std::fs::remove_file(&got).unwrap();
        // Cut short, sent elsewhere, stopped: nothing is left behind.
        assert!(fetch(&serve("HTTP/1.1 200 OK\r\nContent-Length: 50\r\nConnection: close\r\n\r\n", b"hello"), "", &link, &dir, part, &Progress::default()).is_err());
        assert!(fetch(&serve("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/x.7z\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", b""), "", &link, &dir, part, &Progress::default()).is_err());
        let stopped = Progress::default();
        stopped.stop.store(true, Ordering::Relaxed);
        assert_eq!(fetch(&serve("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n", b"hello"), "", &link, &dir, part, &stopped).unwrap_err(), STOPPED);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_programs_command_gets_the_link() {
        let (program, words) = command_for(r#""C:\Mod Storage\MO2\nxmhandler.exe" "%1""#, "nxm://skyrim/mods/1/files/2").unwrap();
        assert_eq!((program.to_str().unwrap(), words), (r"C:\Mod Storage\MO2\nxmhandler.exe", vec!["nxm://skyrim/mods/1/files/2".to_string()]));
        assert_eq!(command_for(r"C:\a.exe -d %1", "L").unwrap().1, ["-d", "L"]);
        assert!(command_for("", "L").is_none());
    }

    #[test]
    fn a_key_is_cleaned_and_never_shown() {
        assert_eq!(clean_key("  abcdefghijklmnop\n==\r\n").unwrap(), "abcdefghijklmnop==");
        assert!(clean_key("short").is_err() && clean_key(&"é".repeat(40)).is_err());
    }

    /// Asks the real Nexus, so only by hand: `NEXUS_NAMES` is a file of folder names, one a line,
    /// and `NEXUS_OUT` the folder that gets the answer.
    #[test]
    #[ignore]
    fn the_real_nexus_answers() {
        let names = std::fs::read_to_string(std::env::var("NEXUS_NAMES").unwrap()).unwrap();
        let all: Vec<Named> = names.lines().filter_map(named).collect();
        let ids: std::collections::BTreeSet<u32> = all.iter().map(|n| n.mod_id).collect();
        let began = std::time::Instant::now();
        let pages = look(&ids.iter().copied().collect::<Vec<_>>()).unwrap();
        println!("{} files, {} pages of {} in {:.1} s", all.len(), pages.len(), ids.len(), began.elapsed().as_secs_f64());
        let news: Vec<Option<News>> = all.iter().map(|n| pages.get(&n.mod_id).and_then(|p| p.news(n))).collect();
        let count = |f: fn(&Option<News>) -> bool| news.iter().filter(|n| f(n)).count();
        println!("newest {}, update {}, old {}, not said {}", count(|n| matches!(n, Some(News::Newest))), count(|n| matches!(n, Some(News::Update(_)))), count(|n| matches!(n, Some(News::Look))), count(Option::is_none));
        for (n, news) in all.iter().zip(&news) {
            if !matches!(news, Some(News::Newest)) {
                println!("{} {}: {news:?}", n.short, n.version);
            }
        }
        Known { checked: "2026-12-29T12-00-00Z".into(), pages, skipped: BTreeMap::new() }.write(Path::new(&std::env::var("NEXUS_OUT").unwrap())).unwrap();
        // A key Nexus does not know is told apart from no connection.
        println!("{:?}", account("not-a-real-key-at-all"));
    }

    #[test]
    fn what_is_known_is_kept() {
        let dir = std::env::temp_dir().join(format!("nvf-known-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut known = Known { checked: "x".into(), ..Known::default() };
        known.pages.insert(5, Page { files: vec![file(1, 2, "A", "1", 3, "MAIN")], ..Page::default() });
        known.skipped.insert("a".into(), 1);
        known.write(&dir).unwrap();
        assert_eq!(Known::read(&dir), known);
        std::fs::write(dir.join(KNOWN), "broken").unwrap();
        assert_eq!(Known::read(&dir), Known::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
