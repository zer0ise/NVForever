//! Files of mods that the launcher changed, each with the version from before and the one after, so
//! that every change can be put back and done again. `edits.json` in the launcher's home lists
//! them, and the versions are in `edits/`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const LOG: &str = "edits.json";
const DIR: &str = "edits";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    /// Its folder below `edits/`, made from the time.
    pub id: String,
    /// What made it: xFix, or the name of a program.
    pub by: String,
    /// What was done, in a few words.
    pub what: String,
    /// The mod, and the file in it with `/` between folders.
    pub owner: String,
    pub file: String,
    /// The mod had no such file before.
    #[serde(default)]
    pub fresh: bool,
    #[serde(default)]
    pub undone: bool,
}

impl Edit {
    /// Made to a plugin, by xFix or xPatch; the others are to models.
    pub fn of_a_plugin(&self) -> bool {
        self.by == "xFix" || self.by == "xPatch"
    }

    fn live(&self, home: &Path) -> PathBuf {
        home.join("mods").join(&self.owner).join(&self.file)
    }

    fn kept(&self, home: &Path, undone: bool) -> PathBuf {
        let name = self.file.rsplit('/').next().unwrap_or(&self.file);
        home.join(DIR).join(&self.id).join(if undone { "before" } else { "after" }).join(name)
    }
}

fn at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    path.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(at(path))?;
    fnv_install::write_whole(path, bytes).map_err(|e| e.to_string())
}

/// The list, oldest first. A list that can't be read is an error, as writing it anew would lose it.
pub fn read(home: &Path) -> Result<Vec<Edit>, String> {
    let path = home.join(LOG);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(at(&path)(e)),
    }
}

fn save(home: &Path, all: &[Edit]) -> Result<(), String> {
    write(&home.join(LOG), &serde_json::to_vec_pretty(all).map_err(|e| e.to_string())?)
}

/// Changes a file of a mod to `after`. `before` is what the change was made from: a file that is
/// something else by now is left alone. None: there is no file yet.
pub fn make(home: &Path, mut edit: Edit, before: Option<&[u8]>, after: &[u8]) -> Result<(), String> {
    edit.fresh = before.is_none();
    let mut all = read(home)?;
    let live = edit.live(home);
    let now = match std::fs::read(&live) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(at(&live)(e)),
    };
    if now.as_deref() != before {
        return Err(format!("{} changed in the meantime. Open it again and look once more.", edit.file));
    }
    // Two in the same second.
    let stamp = edit.id.clone();
    let mut n = 2;
    while home.join(DIR).join(&edit.id).exists() {
        edit.id = format!("{stamp}--{n}");
        n += 1;
    }
    if let Some(before) = before {
        write(&edit.kept(home, true), before)?;
    }
    write(&edit.kept(home, false), after)?;
    // The list first: a stop in between leaves a change that can be put back to what it is.
    all.push(edit);
    save(home, &all)?;
    write(&live, after)
}

/// Puts the change at `id` back, or does it again. What the file is now is kept in place of the
/// version it was, so a later change by hand isn't lost either.
pub fn flip(home: &Path, id: &str) -> Result<Edit, String> {
    let mut all = read(home)?;
    let edit = all.iter_mut().find(|e| e.id == id).ok_or("That change isn't in the list any more.")?;
    let live = edit.live(home);
    if edit.fresh {
        // Not there, and there again.
        let kept = edit.kept(home, false);
        if edit.undone {
            if live.exists() {
                return Err(format!("{} has another {} by now.", edit.owner, edit.file));
            }
            write(&live, &std::fs::read(&kept).map_err(at(&kept))?)?;
        } else {
            let now = std::fs::read(&live).map_err(|_| format!("{} isn't in {} any more.", edit.file, edit.owner))?;
            write(&kept, &now)?;
            std::fs::remove_file(&live).map_err(at(&live))?;
        }
        edit.undone = !edit.undone;
        let done = edit.clone();
        save(home, &all)?;
        return Ok(done);
    }
    let now = std::fs::read(&live).map_err(|_| format!("{} isn't in {} any more.", edit.file, edit.owner))?;
    let kept = edit.kept(home, !edit.undone);
    let next = std::fs::read(&kept).map_err(at(&kept))?;
    write(&edit.kept(home, edit.undone), &now)?;
    write(&live, &next)?;
    edit.undone = !edit.undone;
    let done = edit.clone();
    save(home, &all)?;
    Ok(done)
}

/// Whether a later change to the same file stands, which putting this one back would take along.
pub fn covered(all: &[Edit], id: &str) -> bool {
    let Some(i) = all.iter().position(|e| e.id == id) else { return false };
    all[i + 1..].iter().any(|e| !e.undone && e.owner == all[i].owner && e.file.eq_ignore_ascii_case(&all[i].file))
}

/// A mod got another name: its changes can still be put back.
pub fn mod_renamed(home: &Path, from: &str, to: &str) -> Result<(), String> {
    let mut all = read(home)?;
    if !all.iter().any(|e| e.owner == from) {
        return Ok(());
    }
    all.iter_mut().filter(|e| e.owner == from).for_each(|e| e.owner = to.to_string());
    save(home, &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_goes_back_and_forth_and_loses_nothing() {
        let home = std::env::temp_dir().join(format!("nvf-edits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let live = home.join("mods/A mod/a.esp");
        std::fs::create_dir_all(live.parent().unwrap()).unwrap();
        std::fs::write(&live, "one").unwrap();
        let edit = |id: &str| Edit { id: id.into(), by: "xFix".into(), what: "took out B.esm".into(), owner: "A mod".into(), file: "a.esp".into(), fresh: false, undone: false };
        let now = || std::fs::read_to_string(&live).unwrap();
        assert!(make(&home, edit("t"), Some(b"other"), b"two").is_err(), "changed since it was read");
        assert_eq!((now().as_str(), read(&home).unwrap().len()), ("one", 0));
        make(&home, edit("t"), Some(b"one"), b"two").unwrap();
        make(&home, edit("t"), Some(b"two"), b"three").unwrap();
        let ids: Vec<String> = read(&home).unwrap().into_iter().map(|e| e.id).collect();
        assert_eq!((now().as_str(), ids[0].as_str(), ids[1].as_str()), ("three", "t", "t--2"));
        assert!(covered(&read(&home).unwrap(), "t") && !covered(&read(&home).unwrap(), "t--2"));
        assert!(flip(&home, "t--2").unwrap().undone);
        assert_eq!(now(), "two");
        // By hand in between.
        std::fs::write(&live, "two and a bit").unwrap();
        flip(&home, "t").unwrap();
        assert_eq!(now(), "one");
        flip(&home, "t").unwrap();
        assert_eq!(now(), "two and a bit");
        std::fs::rename(home.join("mods/A mod"), home.join("mods/B mod")).unwrap();
        assert!(flip(&home, "t").is_err());
        mod_renamed(&home, "A mod", "B mod").unwrap();
        flip(&home, "t").unwrap();
        assert_eq!(std::fs::read_to_string(home.join("mods/B mod/a.esp")).unwrap(), "one");
        // A file that wasn't there before.
        let fresh = Edit { id: "n".into(), owner: "New".into(), file: "meshes/a.nif".into(), ..edit("n") };
        let new = home.join("mods/New/meshes/a.nif");
        make(&home, fresh.clone(), None, b"made").unwrap();
        assert!(make(&home, fresh, None, b"again").is_err(), "it is there now");
        assert!(flip(&home, "n").unwrap().undone && !new.exists());
        flip(&home, "n").unwrap();
        assert_eq!(std::fs::read(&new).unwrap(), b"made");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
