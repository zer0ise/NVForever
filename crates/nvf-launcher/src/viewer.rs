//! Photographs of the game's models by `nvf-viewer`, which comes with the launcher. It draws in a
//! window: on Windows that window is put on a desktop of its own, so nothing shows and it never
//! takes the keyboard. It reads a small `Data` folder made for the one model.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long a photograph may take.
const MOST: Duration = Duration::from_secs(60);

/// The colour behind a model.
const BEHIND: [u8; 3] = [46, 48, 53];

/// The viewer beside the launcher, when it is there.
pub fn program() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    // The test builds stand elsewhere.
    let dir = std::env::var_os("NVF_VIEWER_DIR").map_or(dir, PathBuf::from);
    Some(dir.join(if cfg!(windows) { "nvf-viewer.exe" } else { "nvf-viewer" })).filter(|p| p.is_file())
}

fn arguments(program: &Path, data: &Path, mesh: &str) -> Vec<std::ffi::OsString> {
    let schema = program.parent().unwrap_or(Path::new("")).join("schemas").join("nif");
    vec!["--data".into(), data.into(), "--schema".into(), schema.into(), "--mesh".into(), mesh.replace('/', "\\").into()]
}

/// Opens the model in a window of the viewer's own, to turn it.
pub fn open(data: &Path, mesh: &str) -> Result<std::process::Child, String> {
    let program = program().ok_or("The model viewer isn't beside the launcher.")?;
    let mut command = Command::new(&program);
    command.args(arguments(&program, data, mesh));
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: no console beside it.
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command.spawn().map_err(|e| format!("The model viewer did not start: {e}"))
}

/// Photographs the model `mesh` of the folder `data` into `out`. `stop` is asked while it runs:
/// `Ok(false)` when it was stopped.
pub fn photograph(data: &Path, mesh: &str, out: &Path, stop: &dyn Fn() -> bool) -> Result<bool, String> {
    let program = program().ok_or("The model viewer isn't beside the launcher.")?;
    let mut args = arguments(&program, data, mesh);
    args.extend(["--screenshot".into(), out.into()]);
    let began = Instant::now();
    let mut run = hidden::Run::start(&program, &args)?;
    // The viewer stays open for three seconds after the picture, so it isn't waited for.
    while !run.ended() && !is_whole(out) {
        if stop() {
            return Ok(false);
        }
        if began.elapsed() > MOST {
            return Err("The viewer took too long over this model.".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    drop(run);
    if out.is_file() { Ok(true) } else { Err("The viewer could not draw this model.".into()) }
}

/// Whether the PNG at `path` is written to its end, which is the same twelve bytes in every PNG.
fn is_whole(path: &Path) -> bool {
    const END: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];
    std::fs::read(path).is_ok_and(|bytes| bytes.ends_with(&END))
}

/// The middle of a photograph, without the viewer's words over it.
pub fn trimmed(photo: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = photo.dimensions();
    let side = w.min(h * 6 / 5);
    let mut out = image::imageops::crop_imm(&photo, (w - side) / 2, 0, side, h).to_image();
    // The words are light grey, over the top fifth.
    for (_, _, pixel) in out.enumerate_pixels_mut().filter(|(_, y, _)| *y < h / 5) {
        let [r, g, b, _] = pixel.0;
        if r.min(g).min(b) > 60 && r.max(g).max(b) - r.min(g).min(b) < 14 {
            pixel.0 = [BEHIND[0], BEHIND[1], BEHIND[2], 255];
        }
    }
    out
}

/// The files of the textures a model names, as `textures/…` in lower case. Read from its bytes:
/// every name in it ends in `.dds`.
pub fn textures_of(nif: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let lower = nif.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].windows(4).position(|w| w == b".dds").map(|i| i + from) {
        let start = lower[from..at].iter().rposition(|b| !(b' '..=b'~').contains(b)).map_or(from, |i| i + from + 1);
        let name = String::from_utf8_lossy(&lower[start..at + 4]).replace('\\', "/");
        let name = match name.rfind("textures/") {
            Some(i) => name[i..].to_string(),
            None => format!("textures/{}", name.trim_start_matches('/')),
        };
        if !name.contains(':') && !name.contains("..") && !out.contains(&name) {
            out.push(name);
        }
        from = at + 4;
    }
    out
}

// The Win32 calls (#4592): the crate denies unsafe code everywhere else.
#[cfg(windows)]
#[allow(unsafe_code)]
mod hidden {
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
    use windows_sys::Win32::System::StationsAndDesktops::CreateDesktopW;
    use windows_sys::Win32::System::Threading::{CreateProcessW, TerminateProcess, WaitForSingleObject, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTUPINFOW};

    const DESKTOP: &str = "NVForeverTopModel";

    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    /// Makes the desktop once. It goes with the launcher, and any viewer still on it.
    fn desktop() -> bool {
        static MADE: OnceLock<bool> = OnceLock::new();
        *MADE.get_or_init(|| {
            let name = wide(OsStr::new(DESKTOP));
            const GENERIC_ALL: u32 = 0x1000_0000;
            // SAFETY: `name` ends in a zero and lives over the call; the other pointers may be
            // null [documented: CreateDesktopW]. The handle is kept open on purpose.
            !unsafe { CreateDesktopW(name.as_ptr(), std::ptr::null(), std::ptr::null(), 0, GENERIC_ALL, std::ptr::null()) }.is_null()
        })
    }

    /// One argument, quoted as a Windows program reads it back [documented: Microsoft, "Parsing C
    /// command-line arguments"]: backslashes double before a quote.
    pub fn quoted(arg: &str) -> String {
        if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
            return arg.to_string();
        }
        let mut out = String::from("\"");
        let mut slashes = 0;
        for c in arg.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    out.push_str(&"\\".repeat(slashes + 1));
                    slashes = 0;
                }
                _ => slashes = 0,
            }
            out.push(c);
        }
        out.push_str(&"\\".repeat(slashes));
        out.push('"');
        out
    }

    pub struct Run(HANDLE);

    impl Run {
        pub fn start(program: &Path, args: &[OsString]) -> Result<Run, String> {
            if !desktop() {
                return Err("The model viewer has nowhere to draw.".into());
            }
            let line: Vec<String> = std::iter::once(program.as_os_str()).chain(args.iter().map(OsString::as_os_str)).map(|a| quoted(&a.to_string_lossy())).collect();
            let mut line = wide(OsStr::new(&line.join(" ")));
            let mut place = wide(OsStr::new(&format!("WinSta0\\{DESKTOP}")));
            // SAFETY: both are plain data, for which all zeros is a valid value.
            let (mut start, mut made): (STARTUPINFOW, PROCESS_INFORMATION) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
            start.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            start.lpDesktop = place.as_mut_ptr();
            // SAFETY: `line` is a writable string that ends in a zero, `start` and `made` live over
            // the call, and the pointers left out may be null [documented: CreateProcessW].
            let ok = unsafe { CreateProcessW(std::ptr::null(), line.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, CREATE_NO_WINDOW, std::ptr::null(), std::ptr::null(), &start, &mut made) };
            if ok == 0 {
                return Err(format!("The model viewer did not start: {}", std::io::Error::last_os_error()));
            }
            // SAFETY: a handle this call was given, closed once.
            unsafe { CloseHandle(made.hThread) };
            Ok(Run(made.hProcess))
        }

        pub fn ended(&mut self) -> bool {
            // SAFETY: the process handle is open until `drop`.
            unsafe { WaitForSingleObject(self.0, 0) != WAIT_TIMEOUT }
        }
    }

    impl Drop for Run {
        fn drop(&mut self) {
            if !self.ended() {
                // SAFETY: the handle is of a process this started, and still open.
                unsafe { TerminateProcess(self.0, 1) };
                // SAFETY: as above. Its files are free once it has ended.
                unsafe { WaitForSingleObject(self.0, 5000) };
            }
            // SAFETY: closed once, here.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(not(windows))]
mod hidden {
    use std::ffi::OsString;
    use std::path::Path;

    pub struct Run(std::process::Child);

    impl Run {
        pub fn start(program: &Path, args: &[OsString]) -> Result<Run, String> {
            std::process::Command::new(program).args(args).spawn().map(Run).map_err(|e| format!("The model viewer did not start: {e}"))
        }

        pub fn ended(&mut self) -> bool {
            !matches!(self.0.try_wait(), Ok(None))
        }
    }

    impl Drop for Run {
        fn drop(&mut self) {
            if !self.ended() {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_counts_once_it_is_whole() {
        let path = std::env::temp_dir().join(format!("nvf-whole-{}.png", std::process::id()));
        assert!(!is_whole(&path));
        image::RgbaImage::new(3, 2).save(&path).unwrap();
        assert!(is_whole(&path));
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        assert!(!is_whole(&path));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn the_textures_a_model_names_are_found() {
        let nif = b"\x10\0\0\0textures\\Clutter\\A.dds\x1a\0\0\0Data\\Textures\\Clutter\\A_n.DDS\0\x05\0\0\0b.dds\x09\0\0\0C:\\x\\c.dds\x04textures/clutter/a.dds";
        assert_eq!(textures_of(nif), ["textures/clutter/a.dds", "textures/clutter/a_n.dds", "textures/b.dds"]);
        assert!(textures_of(b"no texture here").is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn arguments_are_quoted_as_a_program_reads_them() {
        assert_eq!(hidden::quoted("--mesh"), "--mesh");
        assert_eq!(hidden::quoted("C:\\a b\\"), "\"C:\\a b\\\\\"");
        assert_eq!(hidden::quoted("a\"b"), "\"a\\\"b\"");
        assert_eq!(hidden::quoted(""), "\"\"");
    }

    #[test]
    fn the_viewers_words_are_taken_off_a_photograph() {
        let mut photo = image::RgbaImage::from_pixel(1280, 800, image::Rgba([46, 48, 53, 255]));
        photo.put_pixel(600, 20, image::Rgba([250, 250, 250, 255]));
        photo.put_pixel(601, 20, image::Rgba([200, 40, 40, 255]));
        photo.put_pixel(600, 400, image::Rgba([250, 250, 250, 255]));
        let out = trimmed(photo);
        assert_eq!(out.dimensions(), (960, 800));
        assert_eq!(out.get_pixel(440, 20).0, [46, 48, 53, 255]);
        assert_eq!(out.get_pixel(441, 20).0, [200, 40, 40, 255]);
        assert_eq!(out.get_pixel(440, 400).0, [250, 250, 250, 255]);
    }
}
