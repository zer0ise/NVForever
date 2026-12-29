//! Files a tool or an installer left in the game's `Data` folder. The launcher keeps a list of
//! what was there (`data-files.txt` in its home) and shows what has come since, so it can be
//! made into a mod. The game's folder is only read: the new mod gets copies.

use std::collections::BTreeMap;
use std::path::Path;

/// The list, in the launcher's home: a first line with when it was made, then
/// `size<TAB>time<TAB>path` a line.
pub const FILE: &str = "data-files.txt";

/// Each file by its path below `Data`, in lower case with `/`: its path as it is written, its
/// size and its time in seconds.
pub type Files = BTreeMap<String, (String, u64, u64)>;

/// Every file under `data`. A link is not followed.
pub fn list(data: &Path) -> Files {
    let mut out = Files::new();
    let mut dirs = vec![(data.to_path_buf(), String::new())];
    while let Some((dir, below)) = dirs.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        for entry in read.flatten() {
            let (Ok(kind), Some(name)) = (entry.file_type(), entry.file_name().to_str().map(str::to_string)) else { continue };
            let rel = if below.is_empty() { name } else { format!("{below}/{name}") };
            if kind.is_dir() {
                dirs.push((entry.path(), rel));
            } else if kind.is_file() {
                let Ok(meta) = entry.metadata() else { continue };
                let time = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                out.insert(rel.to_lowercase(), (rel, meta.len(), time));
            }
        }
    }
    out
}

pub fn text(stamp: &str, files: &Files) -> String {
    let lines = files.values().map(|(path, size, time)| format!("{size}\t{time}\t{path}\n"));
    std::iter::once(format!("{stamp}\n")).chain(lines).collect()
}

/// The list and when it was made. `None` when `text` is not one.
pub fn read(text: &str) -> Option<(String, Files)> {
    let mut lines = text.lines();
    let stamp = lines.next()?.trim().to_string();
    let line = |l: &str| {
        let mut part = l.splitn(3, '\t');
        let (size, time, path) = (part.next()?.parse().ok()?, part.next()?.parse().ok()?, part.next()?);
        Some((path.to_lowercase(), (path.to_string(), size, time)))
    };
    let files: Files = lines.filter_map(line).collect();
    (!stamp.is_empty() && !stamp.contains('\t')).then_some((stamp, files))
}

/// What `now` has that `was` had not, and what was written again since: the paths as written.
/// Sorting tools only change the time of a plugin or an archive, which makes nothing new.
pub fn since(was: &Files, now: &Files) -> Vec<String> {
    let only_time = |key: &str| [".esm", ".esp", ".bsa"].iter().any(|e| key.ends_with(e));
    now.iter()
        .filter(|(key, (_, size, time))| was.get(*key).is_none_or(|(_, s, t)| s != size || (t != time && !only_time(key))))
        .map(|(_, (path, ..))| path.clone())
        .collect()
}

/// Copies `files` from `data` into the new folder `dest`. What was copied goes again when one
/// of them can't be.
pub fn copy(data: &Path, dest: &Path, files: &[String]) -> Result<(), String> {
    std::fs::create_dir(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let done = files.iter().try_for_each(|rel| {
        let (from, to) = (data.join(rel), dest.join(rel));
        to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::copy(&from, &to)).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()))
    });
    if done.is_err() {
        let _ = std::fs::remove_dir_all(dest);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_came_since_is_found_and_copied() {
        let root = std::env::temp_dir().join(format!("nvf-new-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("Data");
        std::fs::create_dir_all(data.join("Meshes")).unwrap();
        std::fs::write(data.join("Game.esm"), "game").unwrap();
        std::fs::write(data.join("Meshes/old.nif"), "old").unwrap();
        let was = list(&data);
        assert_eq!(read(&text("2026-01-02 03-04-05", &was)), Some(("2026-01-02 03-04-05".to_string(), was.clone())));
        assert!(since(&was, &list(&data)).is_empty());

        std::fs::write(data.join("Meshes/New.nif"), "new").unwrap();
        std::fs::write(data.join("meshes/old.nif").with_file_name("old.nif"), "longer").unwrap();
        let found = since(&was, &list(&data));
        assert_eq!(found, ["Meshes/New.nif", "Meshes/old.nif"]);

        let dest = root.join("A mod");
        copy(&data, &dest, &found).unwrap();
        assert_eq!(std::fs::read_to_string(dest.join("Meshes/New.nif")).unwrap(), "new");
        assert!(data.join("Meshes/New.nif").is_file(), "the game's folder keeps its files");
        // A mod that is there already is left alone, and half a copy does not stay.
        assert!(copy(&data, &dest, &found).is_err() && dest.join("Meshes/New.nif").is_file());
        assert!(copy(&data, &root.join("B"), &["Meshes/New.nif".into(), "gone.nif".into()]).is_err());
        assert!(!root.join("B").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_plugin_that_only_got_another_time_is_not_new() {
        let one = |size, time| Files::from([("a.esp".to_string(), ("a.esp".to_string(), size, time)), ("b.dds".to_string(), ("b.dds".to_string(), size, time))]);
        assert_eq!(since(&one(1, 1), &one(1, 2)), ["b.dds"]);
        assert_eq!(since(&one(1, 1), &one(2, 2)), ["a.esp", "b.dds"]);
        assert_eq!(read("no list\there"), None);
        assert_eq!(read(""), None);
    }
}
