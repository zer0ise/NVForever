//! Saved sets of what the player decided on one of the Mods page's tabs: each a file with the
//! texts of the files those decisions are kept in, so one can be put in the place of another.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The folder they are in, in the launcher's home, with one for each kind of set.
const DIR: &str = "config-sets";

/// The set made the first time, from what was decided before there were sets.
pub const FIRST: &str = "My choices";

/// By the name of the file each text belongs in.
pub type Set = BTreeMap<String, String>;

pub fn dir(home: &Path, kind: &str) -> PathBuf {
    home.join(DIR).join(kind)
}

pub fn path(home: &Path, kind: &str, name: &str) -> PathBuf {
    dir(home, kind).join(format!("{name}.json"))
}

/// The sets of `kind` that can be read, by name.
pub fn list(home: &Path, kind: &str) -> Vec<(String, Set)> {
    let files = std::fs::read_dir(dir(home, kind)).into_iter().flatten().flatten().map(|e| e.path());
    let mut out: Vec<(String, Set)> = files
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?)))
        .collect();
    out.sort_by_cached_key(|(name, _)| name.to_lowercase());
    out
}

/// A set from a file somebody sent. `like` is one of the same tab: only what that has is taken,
/// and a file with none of it is not for this tab.
pub fn read_file(path: &Path, like: &Set) -> Result<Set, String> {
    const MOST: u64 = 16 << 20;
    let size = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?.len();
    let mut set: Set = Some(size).filter(|s| *s <= MOST).and_then(|_| std::fs::read(path).ok()).and_then(|b| serde_json::from_slice(&b).ok()).ok_or("That file isn't a set from Config.")?;
    set.retain(|file, _| like.contains_key(file));
    if set.is_empty() { Err("That set is for another tab. Open Config there and import it.".into()) } else { Ok(set) }
}

pub fn save(home: &Path, kind: &str, name: &str, set: &Set) -> Result<(), String> {
    let (dir, path) = (dir(home, kind), path(home, kind, name));
    let text = serde_json::to_vec_pretty(set).map_err(|e| e.to_string())?;
    // Whole or not at all: it may be written over an older one of the name.
    let part = dir.join(format!("{name}.part"));
    std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&part, text)).and_then(|()| std::fs::rename(&part, &path)).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_comes_back_as_it_was_and_each_kind_has_its_own() {
        let home = std::env::temp_dir().join(format!("nvf-sets-{}", std::process::id()));
        let set: Set = [("a.txt".to_string(), "one\ntwo\n".to_string()), ("b.txt".into(), String::new())].into();
        assert!(list(&home, "sorting").is_empty());
        save(&home, "sorting", "Night build", &set).unwrap();
        save(&home, "sorting", "another", &Set::new()).unwrap();
        save(&home, "sorting", "another", &set).unwrap();
        std::fs::write(dir(&home, "sorting").join("broken.json"), "{").unwrap();
        assert_eq!(list(&home, "sorting"), [("another".to_string(), set.clone()), ("Night build".into(), set)]);
        assert!(list(&home, "conflicts").is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn somebodys_file_gives_only_what_belongs_on_the_tab() {
        let home = std::env::temp_dir().join(format!("nvf-sets-in-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let like: Set = [("rules.txt".to_string(), String::new())].into();
        let file = |name: &str, text: &str| {
            std::fs::write(home.join(name), text).unwrap();
            read_file(&home.join(name), &like)
        };
        assert_eq!(file("a.json", r#"{"rules.txt":"one","../evil.exe":"two"}"#).unwrap(), [("rules.txt".to_string(), "one".to_string())].into());
        assert!(file("b.json", r#"{"hidden.txt":""}"#).unwrap_err().contains("another tab"));
        assert!(file("c.json", "not json").unwrap_err().contains("isn't a set"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
