//! How long the game took to start and load, read from its event logs (`events-*.jsonl` in the
//! logs folder) and kept in the mod manager's log. The game keeps only its last few logs
//! (`KEEP_LOGS` in nvforever's crash.rs); the lines made here stay.

use crate::modlist::{append_log, LogKind};
use std::collections::HashSet;
use std::path::Path;

/// Adds the times of every game log in `logs` that `mods.log` does not have yet. Returns how
/// many lines it wrote.
pub(crate) fn record(logs: &Path) -> usize {
    let log = logs.join("mods.log");
    let known = std::fs::read_to_string(&log).unwrap_or_default();
    let known: HashSet<&str> = known.lines().collect();
    let mut names: Vec<String> = std::fs::read_dir(logs).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("events-") && n.ends_with(".jsonl")).collect();
    names.sort();
    let mut wrote = 0;
    for name in names {
        let Some(began) = began(&name) else { continue };
        // Read as bytes: the game may be in the middle of writing the last line.
        let Ok(bytes) = std::fs::read(logs.join(&name)) else { continue };
        for (ms, text) in times(&String::from_utf8_lossy(&bytes)) {
            let line = LogKind::Time.line(began + ms / 1000, &text);
            if !known.contains(line.as_str()) && append_log(&log, &line).is_ok() {
                wrote += 1;
            }
        }
    }
    wrote
}

/// Seconds since 1970 of an event log's name, `events-YYYYMMDD-HHMMSS-<process>.jsonl` (UTC).
fn began(name: &str) -> Option<u64> {
    let mut parts = name.strip_prefix("events-")?.split('-');
    utc_secs(parts.next()?, parts.next()?)
}

/// Seconds since 1970 of `YYYYMMDD` and `HHMMSS`, UTC.
pub(crate) fn utc_secs(day: &str, time: &str) -> Option<u64> {
    if day.len() != 8 || time.len() != 6 {
        return None;
    }
    let num = |text: &str, from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (y, m, d) = (num(day, 0, 4)?, num(day, 4, 6)?, num(day, 6, 8)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days since 1970, with the year counted from March so a leap day is its last.
    let y = if m <= 2 { y - 1 } else { y };
    let of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = 365 * y + y / 4 - y / 100 + y / 400 + of_year - 719_468;
    u64::try_from(days * 86_400 + num(time, 0, 2)? * 3600 + num(time, 2, 4)? * 60 + num(time, 4, 6)?).ok()
}

/// The times in one event log: milliseconds after the game's start, and what to say.
fn times(text: &str) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    let mut before = String::new();
    let mut save: Option<String> = None;
    for line in text.lines() {
        // Few lines of many are wanted: only those are read as JSON.
        if !["start: before the window: ", "load: engine state of ", "main menu: open (", "loading screen down after "].iter().any(|w| line.contains(w)) {
            continue;
        }
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let (Some(t), Some(msg)) = (event["t"].as_u64(), event["msg"].as_str()) else { continue };
        if let Some(rest) = msg.strip_prefix("start: before the window: ") {
            before = format!("before the window {}", longest(rest));
        } else if let Some(rest) = msg.strip_prefix("load: engine state of ") {
            save = rest.split(['\\', '/']).next_back().and_then(|f| f.split(".nvfsave").next()).map(str::to_string);
        } else if msg.starts_with("main menu: open (") && !msg.contains("player 2") {
            out.push((t, format!("game start to main menu: {}{}", secs(t), detail(&[&before]))));
        } else if let Some(rest) = msg.strip_prefix("loading screen down after ") {
            let took = rest.split(" s").next().and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0);
            if rest.contains("(the start: ") {
                let what = save.as_ref().map_or_else(|| "playing".to_string(), |s| format!("playing {s}"));
                out.push((t, format!("game start to {what}: {}{}", secs(t), detail(&[&before, &format!("loading screen {took:.1} s")]))));
            } else {
                let place = event["where"].as_str().and_then(|w| w.split(", position").next()).map(|w| format!(", {w}")).unwrap_or_default();
                out.push((t, format!("loading screen: {took:.1} s{place}")));
            }
        }
    }
    out
}

fn secs(ms: u64) -> String {
    format!("{:.1} s", ms as f64 / 1000.0)
}

fn detail(parts: &[&str]) -> String {
    let parts: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() { String::new() } else { format!(" ({})", parts.join("; ")) }
}

/// `11.25 s (plugins 0.30 s, archives 5.65 s, …)` with only its three longest parts.
fn longest(text: &str) -> String {
    let (total, parts) = text.split_once(" (").unwrap_or((text, ""));
    let mut parts: Vec<(f64, &str)> = parts
        .trim_end_matches(')')
        .split(", ")
        .filter_map(|p| {
            let (name, took) = p.trim_end_matches(" s").rsplit_once(' ')?;
            Some((took.parse().ok()?, name))
        })
        .collect();
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let parts: Vec<String> = parts.into_iter().take(3).map(|(took, name)| format!("{name} {took:.1} s")).collect();
    let total = total.trim_end_matches(" s").parse::<f64>().map_or_else(|_| total.to_string(), |n| format!("{n:.1} s"));
    if parts.is_empty() { total } else { format!("{total}: {}", parts.join(", ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = r#"{"t":12708,"frame":0,"level":"INFO","target":"nvforever::start_times","msg":"start: before the window: 9.03 s (plugins 0.24 s, save 0.17 s, archives 4.04 s, index 1.62 s, other 2.01 s)"}
{"t":15000,"msg":"something else"}
{"t":15712,"frame":0,"level":"INFO","target":"nvf_play::save","msg":"load: engine state of %USERPROFILE%\\Documents\\saves\\Nightly\\quicksave.nvfsave put back (11 part(s) from other modules)"}
{"t":18176,"frame":80,"level":"INFO","target":"nvf_play::loading","msg":"loading screen down after 4.69 s (the start: cells, actors and scripts ready); the test aids count from now","where":"interior BisonSteve02, position 1045, -2391, 338"}
{"t":90500,"frame":900,"level":"INFO","target":"nvf_play::loading","msg":"loading screen down after 2.31 s","where":"interior VikkiVance, position 1, 2, 3"}
{"t":95000,"frame":900,"level":"INFO","target":"nvf_play::loading","msg":"loading screen down af"#;

    #[test]
    fn a_start_a_menu_and_a_door_are_told() {
        assert_eq!(
            times(LOG),
            [
                (18176, "game start to playing quicksave: 18.2 s (before the window 9.0 s: archives 4.0 s, other 2.0 s, index 1.6 s; loading screen 4.7 s)".to_string()),
                (90500, "loading screen: 2.3 s, interior VikkiVance".to_string()),
            ]
        );
        let menu = r#"{"t":11000,"msg":"main menu: open (12 loading screens, 3 saves)"}"#;
        assert_eq!(times(menu), [(11000, "game start to main menu: 11.0 s".to_string())]);
        assert!(times(r#"{"t":11000,"msg":"main menu: open (player 2's: black, no entries)"}"#).is_empty());
    }

    #[test]
    fn a_log_name_gives_its_time() {
        assert_eq!(began("events-20261229-073518-5392.jsonl"), Some(1_798_529_718));
        assert_eq!(began("events-19700101-000001-1.jsonl"), Some(1));
        assert_eq!(began("events-20240229-120000-1.jsonl"), Some(1_709_208_000));
        assert_eq!(began("events-nonsense.jsonl"), None);
    }

    #[test]
    fn a_log_is_recorded_once() {
        let dir = std::env::temp_dir().join(format!("nvf-game-times-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("events-20261229-084953-1.jsonl"), LOG).unwrap();
        assert_eq!(record(&dir), 2);
        assert_eq!(record(&dir), 0);
        let text = std::fs::read_to_string(dir.join("mods.log")).unwrap();
        assert!(text.lines().all(|l| l.contains(" [Time] ")), "{text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
