//! The console's `xfind`: which record the selected thing is, written down for the launcher
//! (`xedit-go.txt` in NVForever's folder). The launcher takes the file away, opens xEdit on
//! the player's list when it isn't open, and goes to the record there [design]. The plugin's
//! name goes with the number, as xEdit's list may leave plugins out and count differently.

use crate::PlayData;
use std::path::Path;

/// The launcher's name for it: `crates/nvf-launcher/src/xedit.rs`, `GO`.
const GO: &str = "xedit-go.txt";

/// The line for `id`: its plugin and its number there. `name`: a plugin's by its place in the
/// load order. None for what this game made itself.
fn line<'a>(id: u32, name: impl Fn(usize) -> Option<&'a str>) -> Option<String> {
    Some(format!("{}\t{:06X}", name((id >> 24) as usize)?, id & 0x00FF_FFFF))
}

fn write(dir: &Path, line: &str) -> Result<(), String> {
    // Whole or not at all: the launcher may look at any time.
    let (part, file) = (dir.join("xedit-go.part"), dir.join(GO));
    std::fs::write(&part, line).and_then(|()| std::fs::rename(&part, &file)).map_err(|e| format!("xfind: {}: {e}", file.display()))
}

/// Hands `id` to the launcher. What was handed over, in words.
pub(super) fn send(d: &PlayData, id: u32) -> Result<String, String> {
    let line = line(id, |i| d.lo.plugins.get(i).map(|p| p.name.as_str())).ok_or("This was made while you played, so it's in no plugin and xEdit doesn't have it")?;
    let dir = fnv_install::EngineHome::default_root().ok_or("xfind: there is no NVForever folder")?;
    write(&dir, &line)?;
    let (plugin, number) = line.split_once('\t').unwrap_or((&line, ""));
    Ok(format!("{number} of {plugin}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_goes_by_its_plugin_and_not_by_its_place() {
        let names = ["Game.esm", "A mod.esp"];
        let of = |id| line(id, |i| names.get(i).copied());
        assert_eq!(of(0x0016_1CC5).as_deref(), Some("Game.esm\t161CC5"));
        assert_eq!(of(0x0100_0801).as_deref(), Some("A mod.esp\t000801"));
        assert_eq!(of(0xFF00_0801), None, "made while playing");
        let dir = std::env::temp_dir().join(format!("nvf-xedit-go-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write(&dir, "one").unwrap();
        write(&dir, "two").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(GO)).unwrap(), "two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
