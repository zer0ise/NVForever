//! The Mods page's Log tab: the mod manager's log (`mods.log` in the logs folder), newest last,
//! with lines that can be highlighted, copied and printed.

use super::*;
use std::collections::BTreeSet;

/// The log as the tab shows it, and the highlighted lines.
#[derive(Default)]
pub(super) struct Log {
    lines: Vec<String>,
    picked: BTreeSet<usize>,
    /// Where a Shift+click or a drag grows from.
    anchor: Option<usize>,
    /// A drag that began on a line is still on.
    dragging: bool,
}

impl Log {
    /// The last `n` lines of `text`, each with its time in words.
    fn read(text: &str, n: usize) -> Self {
        let all: Vec<&str> = text.lines().collect();
        Self { lines: all[all.len().saturating_sub(n)..].iter().map(|l| readable(l)).collect(), ..Self::default() }
    }

    /// A click on line `i`: alone, with Ctrl one more or one less, with Shift all from the anchor.
    fn click(&mut self, i: usize, ctrl: bool, shift: bool) {
        match self.anchor.filter(|_| shift) {
            Some(from) => {
                if !ctrl {
                    self.picked.clear();
                }
                self.picked.extend(from.min(i)..=from.max(i));
            }
            None => {
                if !ctrl {
                    self.picked.clear();
                }
                if !(ctrl && self.picked.remove(&i)) {
                    self.picked.insert(i);
                }
                self.anchor = Some(i);
            }
        }
    }

    /// The highlighted lines, or all of them when none is.
    fn text(&self) -> String {
        let chosen = |i: &usize| self.picked.is_empty() || self.picked.contains(i);
        self.lines.iter().enumerate().filter(|(i, _)| chosen(i)).map(|(_, l)| l.as_str()).collect::<Vec<_>>().join("\n")
    }
}

/// A line of `mods.log` with its seconds since 1970 as a date and a time.
fn readable(line: &str) -> String {
    match line.split_once(' ').and_then(|(stamp, rest)| Some((stamp.parse::<u64>().ok()?, rest))) {
        Some((secs, rest)) => format!("{}  {rest}", when(secs)),
        None => line.to_string(),
    }
}

/// `YYYY-MM-DD HH:MM:SS` in the system's time zone.
#[cfg(windows)]
fn when(secs: u64) -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
    let day = crate::codemods::civil_date(secs);
    let mut part = day.split('-').map(|v| v.parse::<u16>().unwrap_or(1));
    let mut next = || part.next().unwrap_or(1);
    let utc = SYSTEMTIME { wYear: next(), wMonth: next(), wDay: next(), wDayOfWeek: 0, wHour: (secs / 3600 % 24) as u16, wMinute: (secs / 60 % 60) as u16, wSecond: (secs % 60) as u16, wMilliseconds: 0 };
    let mut local = utc;
    // SAFETY: both pointers are to live SYSTEMTIME values of this frame, and a null time zone
    // means the system's own.
    #[allow(unsafe_code)]
    let done = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) };
    if done == 0 {
        return utc_words(secs);
    }
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute, local.wSecond)
}

/// The standard library knows no time zones, so elsewhere the time says that it is UTC.
#[cfg(not(windows))]
fn when(secs: u64) -> String {
    utc_words(secs)
}

fn utc_words(secs: u64) -> String {
    format!("{} {:02}:{:02}:{:02} UTC", crate::codemods::civil_date(secs), secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

impl App {
    pub(super) fn log_tab(&mut self, ui: &mut egui::Ui) {
        if self.mod_log.is_none() {
            let text = self.home.as_ref().and_then(|h| std::fs::read_to_string(h.logs().join("mods.log")).ok()).unwrap_or_default();
            self.mod_log = Some(Log::read(&text, LOG_LINES));
        }
        let Some(mut log) = self.mod_log.take() else { return };
        let mut reload = false;
        let mut print = false;
        let mut copy = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mod manager log").small().color(theme::p().accent_text)).on_hover_text("Installs, removals and other changes this page made.");
            reload = ui.add(theme::button(theme::Kind::Regular, "Reload").small()).clicked();
            if let Some(h) = &self.home {
                if ui.add(theme::button(theme::Kind::Regular, "Open logs folder").small()).clicked() {
                    launch::open_folder(&h.logs());
                }
            }
            let some = !log.lines.is_empty();
            print = ui.add_enabled(some, theme::button(theme::Kind::Regular, "Print").small()).on_hover_text("Saves the highlighted lines, or the whole log when none is, as a .txt in the logs folder and opens it.").clicked();
            copy = ui.add_enabled(some, theme::button(theme::Kind::Regular, "Copy").small()).on_hover_text("Copies the highlighted lines, or the whole log when none is (Ctrl+C).").clicked();
            if !log.picked.is_empty() {
                ui.label(RichText::new(format!("{} highlighted", log.picked.len())).small().color(theme::p().weak));
            }
        });
        if log.lines.is_empty() {
            ui.label(RichText::new("Nothing logged yet.").small().color(theme::p().weak));
        }
        // Not while the player types somewhere else, such as the mod search.
        if !ui.ctx().egui_wants_keyboard_input() && ui.is_enabled() {
            copy |= ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
                log.picked = (0..log.lines.len()).collect();
            }
        }
        let font = egui::FontId::monospace(egui::TextStyle::Small.resolve(ui.style()).size);
        let height = ui.fonts_mut(|f| f.row_height(&font)) + 4.0;
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::both().id_salt("mod-log").auto_shrink([false, false]).stick_to_bottom(true).show_rows(ui, height, log.lines.len(), |ui, rows| {
            let (mods, pointer, down) = ui.input(|i| (i.modifiers, i.pointer.interact_pos(), i.pointer.primary_down()));
            log.dragging &= down;
            for i in rows {
                let galley = ui.painter().layout_no_wrap(log.lines[i].clone(), font.clone(), theme::p().text);
                let (rect, row) = ui.allocate_exact_size(egui::vec2((galley.size().x + 12.0).max(ui.available_width()), height), Sense::click_and_drag());
                if log.picked.contains(&i) {
                    ui.painter().rect_filled(rect, 0.0, theme::p().selection);
                } else if row.hovered() {
                    ui.painter().rect_filled(rect, 0.0, theme::p().card);
                }
                ui.painter().galley(rect.min + egui::vec2(6.0, 2.0), galley, theme::p().text);
                if row.clicked() || row.drag_started_by(egui::PointerButton::Primary) {
                    log.click(i, mods.command, mods.shift);
                    log.dragging = down;
                } else if log.dragging && pointer.is_some_and(|p| rect.y_range().contains(p.y) && ui.clip_rect().contains(p)) {
                    // A drag that began on a line highlights every line it passes.
                    log.click(i, mods.command, true);
                }
                row.context_menu(|ui| {
                    if ui.add(theme::button(theme::Kind::Regular, "Copy")).clicked() {
                        copy = true;
                        ui.close();
                    }
                });
            }
        });
        if copy && !log.lines.is_empty() {
            let n = if log.picked.is_empty() { log.lines.len() } else { log.picked.len() };
            ui.ctx().copy_text(log.text());
            self.message = Some((format!("Copied {n} log line{}.", if n == 1 { "" } else { "s" }), false));
        }
        if print {
            self.print_log(&log.text());
        }
        if !reload {
            self.mod_log = Some(log);
        }
    }

    /// Writes `text` to a .txt of its own in the logs folder and opens it. The player's own
    /// text program can send it to paper.
    fn print_log(&mut self, text: &str) {
        let Some(home) = &self.home else { return };
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        // Windows allows no colon in a file name.
        let path = home.logs().join(format!("mod log {}.txt", when(secs).replace(':', "-")));
        // Windows line ends, which every text program there reads.
        let text = if cfg!(windows) { text.replace('\n', "\r\n") + "\r\n" } else { format!("{text}\n") };
        self.message = match std::fs::write(&path, text) {
            Ok(()) => {
                launch::open_folder(&path);
                Some((format!("Saved {}.", path.display()), false))
            }
            Err(e) => Some((format!("{}: {e}", path.display()), true)),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(log: &Log) -> Vec<usize> {
        log.picked.iter().copied().collect()
    }

    #[test]
    fn the_last_lines_are_kept_and_a_time_is_in_words() {
        let log = Log::read("old\n1798469262 installed A\nno time here\n", 2);
        assert_eq!(log.lines.len(), 2);
        assert!(log.lines[0].starts_with("2026-12-2") && log.lines[0].ends_with("  installed A"), "{}", log.lines[0]);
        assert_eq!(log.lines[1], "no time here");
        assert!(utc_words(1_798_469_262).starts_with("2026-12-28 "), "{}", utc_words(1_798_469_262));
    }

    #[test]
    fn lines_are_highlighted_as_in_a_file_list() {
        let mut log = Log::read("a\nb\nc\nd\ne", 9);
        assert_eq!(log.text(), "a\nb\nc\nd\ne", "none highlighted: all of them");
        log.click(1, false, false);
        log.click(3, false, true);
        assert_eq!(picked(&log), [1, 2, 3]);
        assert_eq!(log.text(), "b\nc\nd");
        // Back over the anchor: the range turns round.
        log.click(0, false, true);
        assert_eq!(picked(&log), [0, 1]);
        log.click(4, true, false);
        log.click(0, true, false);
        assert_eq!(picked(&log), [1, 4]);
        log.click(2, false, false);
        assert_eq!(picked(&log), [2]);
    }
}
