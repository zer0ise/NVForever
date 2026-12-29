//! Which program part a crash was in, read from the small dump the game writes beside its logs.
//! Only the two tables that say so are read [documented: Microsoft, minidumpapiset.h
//! `MINIDUMP_HEADER`, `MINIDUMP_DIRECTORY`, `MINIDUMP_MODULE`, `MINIDUMP_EXCEPTION_STREAM`].

const MODULES: u32 = 4;
const EXCEPTION: u32 = 6;
/// The size of one `MINIDUMP_MODULE`.
const MODULE_SIZE: usize = 108;

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// The file name of the module the crash happened in. `None` when `b` is no such dump, or the
/// place is in none of its modules.
pub fn module_of_crash(b: &[u8]) -> Option<String> {
    if b.get(..4)? != b"MDMP" {
        return None;
    }
    let (count, table) = (u32_at(b, 8)?.min(256) as usize, u32_at(b, 12)? as usize);
    let stream = |kind: u32| (0..count).map(|i| table + i * 12).find(|&at| u32_at(b, at) == Some(kind)).and_then(|at| u32_at(b, at + 8)).map(|at| at as usize);
    // The thread's id and a filler, then the record: code, flags, a pointer, the address.
    let place = u64_at(b, stream(EXCEPTION)? + 8 + 16)?;
    let modules = stream(MODULES)?;
    let n = u32_at(b, modules)?.min(4096) as usize;
    let at = (0..n).map(|i| modules + 4 + i * MODULE_SIZE).find(|&at| {
        let (base, size) = (u64_at(b, at).unwrap_or(0), u64::from(u32_at(b, at + 8).unwrap_or(0)));
        place >= base && place - base < size
    })?;
    let name = u32_at(b, at + 20)? as usize;
    let len = u32_at(b, name)? as usize;
    let words: Vec<u16> = b.get(name + 4..(name + 4).checked_add(len.min(2048))?)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let path = String::from_utf16_lossy(&words);
    path.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()).map(str::to_string)
}

/// Whether a module is part of an NVIDIA, AMD or Intel graphics driver, by the names their
/// drivers' files have.
pub fn is_graphics_driver(module: &str) -> bool {
    let m = module.to_ascii_lowercase();
    let starts = ["nvgpucomp", "nvoglv", "nvwgf2", "nvd3dum", "nvrtum", "nvlddmkm", "amdvlk", "amdxc", "atidxx", "atio6axx", "atiumd", "amdxx", "igvk", "igd", "igc", "igxelp", "ig9icd", "ig11icd", "ig12icd"];
    starts.iter().any(|s| m.starts_with(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dump with two modules at 0x1000 and 0x2000, 0x100 long each, and a crash at `place`.
    fn dump(place: u64) -> Vec<u8> {
        let mut b = b"MDMP".to_vec();
        b.extend([0; 4]);
        b.extend(2u32.to_le_bytes());
        b.extend(32u32.to_le_bytes());
        b.resize(32, 0);
        let (exception, modules) = (56u32, 56u32 + 40);
        for (kind, at) in [(MODULES, modules), (EXCEPTION, exception)] {
            b.extend(kind.to_le_bytes());
            b.extend(0u32.to_le_bytes());
            b.extend(at.to_le_bytes());
        }
        b.resize(exception as usize + 24, 0);
        b.extend(place.to_le_bytes());
        b.resize(modules as usize, 0);
        b.extend(2u32.to_le_bytes());
        let mut names = Vec::new();
        let first = modules as usize + 4 + 2 * MODULE_SIZE;
        for (base, name) in [(0x1000u64, "C:\\game\\nvforever.exe"), (0x2000, "C:\\Windows\\nvgpucomp64.dll")] {
            let start = b.len();
            b.extend(base.to_le_bytes());
            b.extend(0x100u32.to_le_bytes());
            b.resize(start + 20, 0);
            b.extend(((first + names.len()) as u32).to_le_bytes());
            b.resize(start + MODULE_SIZE, 0);
            let words: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            names.extend((words.len() as u32).to_le_bytes());
            names.extend(words);
        }
        b.extend(names);
        b
    }

    #[test]
    fn the_module_a_crash_was_in_is_named() {
        assert_eq!(module_of_crash(&dump(0x2010)).as_deref(), Some("nvgpucomp64.dll"));
        assert_eq!(module_of_crash(&dump(0x1000)).as_deref(), Some("nvforever.exe"));
        assert_eq!(module_of_crash(&dump(0x2100)), None);
        assert_eq!(module_of_crash(b"not a dump"), None);
        // Cut short anywhere, it says nothing and never stops the launcher.
        let whole = dump(0x2010);
        for n in 0..whole.len() {
            let _ = module_of_crash(&whole[..n]);
        }
    }

    #[test]
    fn a_driver_is_told_from_the_game() {
        assert!(is_graphics_driver("nvgpucomp64.dll") && is_graphics_driver("AMDVLK64.dll") && is_graphics_driver("igvk64.dll"));
        assert!(!is_graphics_driver("nvforever.exe") && !is_graphics_driver("ntdll.dll") && !is_graphics_driver("nvngx_dlss.dll"));
    }
}
