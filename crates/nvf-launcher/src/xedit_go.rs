//! Going to a record in xEdit from the game's console. `xedit` there writes the selected thing's
//! plugin and number to a file in the home folder; the launcher takes it, opens xEdit when it is
//! not open, and puts the number in xEdit's own FormID box, as a player would by hand.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// What the engine's console writes: `engine/nvf-play/src/console/to_xedit.rs`, `GO`.
const GO: &str = "xedit-go.txt";
/// One older than this is from another time and only goes away.
const OLD: Duration = Duration::from_secs(300);

/// A record by its plugin's name and its number there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Go {
    pub plugin: String,
    pub number: u32,
}

fn read(text: &str) -> Option<Go> {
    let (plugin, number) = text.trim().split_once('\t')?;
    let number = u32::from_str_radix(number, 16).ok().filter(|n| *n < 0x0100_0000)?;
    Some(Go { plugin: plugin.to_string(), number })
}

/// Takes what the console asked for, if there is anything.
pub fn take(home: &Path) -> Option<Go> {
    let file = home.join(GO);
    let age = std::fs::metadata(&file).ok()?.modified().ok()?.elapsed().unwrap_or_default();
    let text = std::fs::read_to_string(&file);
    std::fs::remove_file(&file).ok()?;
    read(&text.ok()?).filter(|_| age < OLD)
}

/// The number xEdit has for it, with these plugins open in this order.
pub fn in_list(go: &Go, open: &[String]) -> Option<u32> {
    let at = open.iter().position(|n| n.eq_ignore_ascii_case(&go.plugin))?;
    Some((u32::try_from(at).ok().filter(|a| *a < 0xFF)? << 24) | go.number)
}

/// Goes to records in an xEdit that is open, on a thread of its own.
pub struct Goer {
    tx: Sender<u32>,
    over: Arc<AtomicBool>,
}

impl Goer {
    /// For the program `pid`. `lost` is called when a record could not be gone to.
    pub fn start(pid: u32, lost: impl Fn(u32) + Send + 'static) -> Goer {
        let (tx, rx) = std::sync::mpsc::channel();
        let over = Arc::new(AtomicBool::new(false));
        let theirs = over.clone();
        std::thread::spawn(move || run(pid, &rx, &theirs, &lost));
        Goer { tx, over }
    }

    pub fn go(&self, id: u32) {
        let _ = self.tx.send(id);
    }
}

impl Drop for Goer {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
    }
}

fn run(pid: u32, rx: &Receiver<u32>, over: &AtomicBool, lost: &dyn Fn(u32)) {
    let mut first = true;
    while let Ok(mut id) = rx.recv() {
        // It may still be loading, which takes a minute with a long list.
        for _ in 0..1200 {
            // Only the newest click counts.
            while let Ok(newer) = rx.try_recv() {
                id = newer;
            }
            if over.load(Ordering::Relaxed) {
                return;
            }
            if window::ready(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if !window::go(pid, id, first) && !over.load(Ordering::Relaxed) {
            lost(id);
        }
        first = false;
    }
}

/// What a window of xEdit's answered. Some of them put single bytes in the buffer although
/// asked for wide ones [observed: xEdit 4.1.5p, 2026-12-31]: then two letters stand in each place.
#[cfg(any(windows, test))]
fn words(answer: &[u16]) -> String {
    if answer.first().is_none_or(|c| *c < 0x2000) {
        return String::from_utf16_lossy(answer);
    }
    let bytes: Vec<u8> = answer.iter().flat_map(|c| c.to_le_bytes()).take_while(|b| *b != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// xEdit's window. Its FormID box is the leftmost of the labelled boxes at the top, and what it
/// went to stands in a line over the page [observed: xEdit 4.1.5p, 2026-12-31: the box filled and
/// Enter sent from another program opened the record].
#[cfg(windows)]
#[allow(unsafe_code)]
mod window {
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    struct Child {
        window: HWND,
        kind: String,
        shown: bool,
        at: (i32, i32),
    }

    fn kind(window: HWND) -> String {
        let mut name = [0u16; 64];
        // SAFETY: the buffer is as long as is said, and any handle may be asked about.
        let n = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
        String::from_utf16_lossy(&name[..usize::try_from(n).unwrap_or(0)])
    }

    /// Asks another program's window, and gives up when it doesn't answer.
    fn send(window: HWND, message: u32, a: usize, b: isize) -> usize {
        let mut out = 0usize;
        // SAFETY: `a` and `b` are lengths and pointers to buffers that outlive the call, which
        // returns only when the window has answered or was given up on.
        unsafe { SendMessageTimeoutW(window, message, a, b, SMTO_ABORTIFHUNG, 3000, &mut out) };
        out
    }

    fn text(window: HWND) -> String {
        let len = send(window, WM_GETTEXTLENGTH, 0, 0).min(20_000_000);
        let mut buffer = vec![0u16; len + 1];
        let n = send(window, WM_GETTEXT, buffer.len(), buffer.as_mut_ptr() as isize).min(len);
        super::words(&buffer[..n])
    }

    struct Search {
        pid: u32,
        found: Vec<HWND>,
    }

    unsafe extern "system" fn top(window: HWND, to: LPARAM) -> i32 {
        let mut pid = 0;
        // SAFETY: `to` is the `Search` that `main` holds during the whole enumeration.
        unsafe {
            GetWindowThreadProcessId(window, &mut pid);
            let search = &mut *(to as *mut Search);
            if pid == search.pid && IsWindowVisible(window) != 0 {
                search.found.push(window);
            }
        }
        1
    }

    unsafe extern "system" fn child(window: HWND, to: LPARAM) -> i32 {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: `to` is the list that `children` holds during the whole enumeration.
        unsafe {
            GetWindowRect(window, &mut r);
            let list = &mut *(to as *mut Vec<Child>);
            list.push(Child { window, kind: kind(window), shown: IsWindowVisible(window) != 0, at: (r.top, r.left) });
        }
        1
    }

    fn main(pid: u32) -> Option<HWND> {
        let mut search = Search { pid, found: Vec::new() };
        // SAFETY: the callback gets a pointer to `search`, which lives past the call.
        unsafe { EnumWindows(Some(top), std::ptr::from_mut(&mut search) as LPARAM) };
        search.found.into_iter().find(|w| kind(*w) == "TfrmMain")
    }

    fn children(window: HWND) -> Vec<Child> {
        let mut list: Vec<Child> = Vec::new();
        // SAFETY: the callback gets a pointer to `list`, which lives past the call.
        unsafe { EnumChildWindows(window, Some(child), std::ptr::from_mut(&mut list) as LPARAM) };
        list
    }

    /// Whether it has loaded the plugins, and no question of its own is in the way.
    pub fn ready(pid: u32) -> bool {
        let Some(main) = main(pid) else { return false };
        // SAFETY: only asks for the window's style.
        let style = unsafe { GetWindowLongW(main, GWL_STYLE) } as u32;
        style & WS_DISABLED == 0 && children(main).iter().any(|c| c.kind == "TMemo" && text(c.window).contains("Background Loader: finished"))
    }

    fn arrived(main: HWND, id: &str) -> bool {
        children(main).iter().any(|c| c.kind == "TEdit" && c.shown && text(c.window).contains(id))
    }

    /// Goes to `id`. `front`: brings the window to the front as well.
    pub fn go(pid: u32, id: u32, front: bool) -> bool {
        let Some(main) = main(pid) else { return false };
        let Some(field) = children(main).into_iter().filter(|c| c.kind == "TLabeledEdit" && c.shown).min_by_key(|c| c.at) else { return false };
        let id = format!("{id:08X}");
        let words: Vec<u16> = id.encode_utf16().chain([0]).collect();
        // SAFETY: `words` ends in a zero and outlives the call, which returns when it was read.
        unsafe { SendMessageW(field.window, WM_SETTEXT, 0, words.as_ptr() as isize) };
        const ENTER: usize = 13;
        for (message, how) in [(WM_KEYDOWN, 0x001C_0001), (WM_CHAR, 0x001C_0001), (WM_KEYUP, 0xC01C_0001u32 as isize)] {
            // SAFETY: posts plain numbers.
            unsafe { PostMessageW(field.window, message, ENTER, how) };
        }
        if front {
            // SAFETY: asks Windows for it; it may refuse, and then the window only blinks.
            unsafe { SetForegroundWindow(main) };
        }
        (0..12).any(|_| {
            std::thread::sleep(Duration::from_millis(250));
            arrived(main, &id)
        })
    }
}

#[cfg(not(windows))]
mod window {
    pub fn ready(_: u32) -> bool {
        true
    }

    pub fn go(_: u32, _: u32, _: bool) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_console_wrote_is_taken_once() {
        let home = std::env::temp_dir().join(format!("nvf-go-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(take(&home), None);
        std::fs::write(home.join(GO), "A mod.esp\t000801").unwrap();
        let go = take(&home).unwrap();
        assert_eq!(go, Go { plugin: "A mod.esp".into(), number: 0x801 });
        assert_eq!(take(&home), None);
        assert_eq!(read("A mod.esp\tFF000801"), None, "made while playing");
        assert_eq!(read("nothing"), None);
        // By its place among the plugins that are open there, which the game may count otherwise.
        let open = ["FalloutNV.esm".to_string(), "Other.esm".into(), "a MOD.esp".into()];
        assert_eq!(in_list(&go, &open), Some(0x0200_0801));
        assert_eq!(in_list(&go, &open[..2]), None);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn an_answer_is_read_either_way() {
        let wide: Vec<u16> = "Background".encode_utf16().collect();
        assert_eq!(words(&wide), "Background");
        let narrow: Vec<u16> = b"Background\0\0".chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]])).chain([0; 4]).collect();
        assert_eq!(words(&narrow), "Background");
        assert_eq!(words(&[]), "");
    }

    /// A real xEdit that is open, by its process in NVF_XEDIT_PID, is sent to a fence of the game's.
    #[test]
    #[ignore = "needs an open xEdit, its process in NVF_XEDIT_PID"]
    fn a_real_xedit_goes_there() {
        let pid = std::env::var("NVF_XEDIT_PID").unwrap().parse().unwrap();
        assert!((0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(500));
            window::ready(pid)
        }));
        assert!(window::go(pid, 0x0016_1CC5, false));
        assert!(window::go(pid, 0x0014_127B, false));
        assert!(!window::go(pid, 0x00FF_FFF0, false), "there is no such record");
    }
}
