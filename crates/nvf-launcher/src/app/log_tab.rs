//! The Mods page's Log tab: the mod manager's log (`mods.log` in the logs folder), newest last,
//! with lines that can be highlighted, copied and printed.

use super::*;
use std::collections::BTreeSet;

/// The log as the tab shows it, and the highlighted lines.
#[derive(Default)]
pub(super) struct Log {
    lines: Vec<String>,
    /// How many lines the whole log has of each kind, in `LogKind::ALL`'s order.
    counts: [usize; LogKind::ALL.len()],
    picked: BTreeSet<usize>,
    /// Where a Shift+click or a drag grows from.
    anchor: Option<usize>,
    /// A drag that began on a line is still on.
    dragging: bool,
}

impl Log {
    /// The last `n` lines of `text` that are of the kind `only` (all of them when it is none),
    /// each with its time in words. By time: the game's own times are added after it ran.
    fn read(text: &str, n: usize, only: Option<LogKind>) -> Self {
        let mut stamp = 0;
        let mut counts = [0; LogKind::ALL.len()];
        let mut all: Vec<(u64, String)> = Vec::new();
        for line in text.lines() {
            let (secs, rest) = match line.split_once(' ').and_then(|(s, rest)| Some((s.parse::<u64>().ok()?, rest))) {
                Some((secs, rest)) => (Some(secs), rest),
                None => (None, line),
            };
            // A line without a time stays after the one above it.
            stamp = secs.unwrap_or(stamp);
            let (kind, words) = LogKind::of(rest);
            counts[kind as usize] += 1;
            if only.is_none_or(|k| k == kind) {
                let time = secs.map_or_else(String::new, |s| format!("{}  ", when(s)));
                all.push((stamp, format!("{time}{:<7} {words}", kind.tag())));
            }
        }
        all.sort_by_key(|(stamp, _)| *stamp);
        let lines = all.split_off(all.len().saturating_sub(n)).into_iter().map(|(_, line)| line).collect();
        Self { lines, counts, ..Self::default() }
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

/// A stamp of the launcher's own (`backup_stamp`: `YYYY-MM-DD-HHMMSS`, UTC) as a date and a time
/// in the system's zone, to the minute. Anything else comes back as it is.
pub(super) fn local_time(stamp: &str) -> String {
    let parts: Vec<&str> = stamp.split('-').collect();
    let secs = match parts[..] {
        [y, m, d, time] => crate::game_times::utc_secs(&format!("{y}{m}{d}"), time),
        _ => None,
    };
    secs.map_or_else(|| stamp.to_string(), to_the_minute)
}

/// Seconds since 1970 as a date and a time in the system's zone.
pub(super) fn to_the_minute(secs: u64) -> String {
    let words = when(secs);
    match words.rfind(':') {
        Some(at) if !words.ends_with("UTC") => words[..at].to_string(),
        _ => words,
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
        // New lines come in by themselves, but not under lines being highlighted.
        if self.mod_log.as_ref().is_some_and(|l| l.picked.is_empty()) && self.log_news.swap(false, Ordering::Relaxed) {
            self.mod_log = None;
        }
        if self.mod_log.is_none() {
            let text = self.home.as_ref().and_then(|h| std::fs::read_to_string(h.logs().join("mods.log")).ok()).unwrap_or_default();
            self.mod_log = Some(Log::read(&text, LOG_LINES, self.log_only));
        }
        let Some(mut log) = self.mod_log.take() else { return };
        let mut reload = false;
        let mut print = false;
        let mut copy = false;
        let mut filtered = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mod manager log").small().color(theme::p().accent_text)).on_hover_text("What was done, how long it took and what went wrong.");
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
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Show").small().color(theme::p().weak));
            let total: usize = log.counts.iter().sum();
            let mut choice = |ui: &mut egui::Ui, only: Option<LogKind>, words: String, tip: &str| {
                if ui.add(theme::selectable(theme::Kind::Regular, self.log_only == only, RichText::new(words)).small()).on_hover_text(tip).clicked() && self.log_only != only {
                    self.log_only = only;
                    filtered = true;
                }
            };
            choice(ui, None, format!("All {total}"), "Every line.");
            for (kind, n) in LogKind::ALL.into_iter().zip(log.counts) {
                let tip = match kind {
                    LogKind::Time => "How long things took: the launcher and the Mods page opening, installs, the game's starts and loading screens.",
                    LogKind::Call => "What you and the launcher did: installs, removals, renames, profiles, the game started and closed.",
                    LogKind::Error => "What went wrong.",
                };
                choice(ui, Some(kind), format!("{} {n}", kind.tag()), tip);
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
        if reload {
            self.log_game_times();
        } else if !filtered {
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
        let log = Log::read("old\n1798469262 installed A\nno time here\n", 2, None);
        assert_eq!(log.lines.len(), 2);
        assert!(log.lines[0].starts_with("2026-12-2") && log.lines[0].ends_with("  [Call]  installed A"), "{}", log.lines[0]);
        assert_eq!(log.lines[1], "[Call]  no time here");
        assert!(utc_words(1_798_469_262).starts_with("2026-12-28 "), "{}", utc_words(1_798_469_262));
    }

    #[test]
    fn a_line_has_a_kind_and_the_filter_keeps_one() {
        let text = "100 [Call] started the game\n300 [Error] no space left\n200 [Time] game start to playing: 18.2 s\n90 The folder X could not be removed: gone\n80 Mods page opened in 220 ms";
        let kinds = |only| Log::read(text, 9, only).lines.iter().map(|l| l.split("  ").nth(1).unwrap().trim().to_string()).collect::<Vec<_>>();
        // By time, though the game's line was written after a later one; old lines by their words.
        let all = Log::read(text, 9, None);
        assert_eq!(all.counts, [2, 1, 2]);
        assert!(all.lines[0].contains("[Time]") && all.lines[1].contains("[Error]") && all.lines[2].contains("[Call]"), "{:?}", all.lines);
        assert!(all.lines[3].ends_with("18.2 s") && all.lines[4].ends_with("no space left"));
        assert_eq!(kinds(Some(LogKind::Error)).len(), 2);
        assert!(Log::read(text, 1, Some(LogKind::Time)).lines[0].ends_with("18.2 s"), "the last ones of the kind");
        assert_eq!(LogKind::Error.line(5, "a\r\n  b"), "5 [Error] a b");
    }

    #[test]
    fn a_stamp_is_a_local_time() {
        // Whatever the zone, the date is within a day and the raw form is gone.
        let said = local_time("2026-12-27-024249");
        assert!(said.starts_with("2026-12-2") && said.contains(' ') && said.contains(':') && !said.contains("024249"), "{said}");
        for odd in ["", "yesterday", "2026-13-27-024249", "2026-12-27-0242"] {
            assert_eq!(local_time(odd), odd);
        }
    }

    #[test]
    fn lines_are_highlighted_as_in_a_file_list() {
        let mut log = Log::read("a\nb\nc\nd\ne", 9, None);
        assert_eq!(log.text().replace("[Call]  ", ""), "a\nb\nc\nd\ne", "none highlighted: all of them");
        log.click(1, false, false);
        log.click(3, false, true);
        assert_eq!(picked(&log), [1, 2, 3]);
        assert_eq!(log.text().replace("[Call]  ", ""), "b\nc\nd");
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
