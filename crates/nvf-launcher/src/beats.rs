//! The player's own answers to "which of these two wins", by the names of the two mods or
//! plugins. They come before every rule.

use std::path::Path;

/// The file they are kept in, in the launcher's home.
pub const FILE: &str = "which-wins.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beat {
    pub winner: String,
    pub loser: String,
    /// One that is off is kept, but doesn't count.
    pub on: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Beats(pub Vec<Beat>);

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Beats {
    /// A line each: `on` or `off`, the winner and the loser.
    pub fn read(text: &str) -> Beats {
        let mut out = Beats::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let mut part = line.split('\t').map(str::trim);
            if let (Some(on), Some(winner), Some(loser)) = (part.next(), part.next(), part.next()) {
                out.set(winner, loser);
                if let Some(last) = out.0.last_mut().filter(|_| on == "off") {
                    last.on = false;
                }
            }
        }
        out
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|b| format!("{}\t{}\t{}\n", if b.on { "on" } else { "off" }, b.winner, b.loser)).collect()
    }

    /// `winner` wins from now on. What was said about the two before no longer counts.
    pub fn set(&mut self, winner: &str, loser: &str) {
        if winner.is_empty() || loser.is_empty() || same(winner, loser) {
            return;
        }
        self.0.retain(|b| !(same(&b.winner, winner) && same(&b.loser, loser) || same(&b.winner, loser) && same(&b.loser, winner)));
        self.0.push(Beat { winner: winner.into(), loser: loser.into(), on: true });
    }

    /// Whether `a` wins over `b`, when the player said so or said the other way round.
    pub fn says(&self, a: &str, b: &str) -> Option<bool> {
        self.0.iter().filter(|x| x.on).find_map(|x| {
            if same(&x.winner, a) && same(&x.loser, b) {
                Some(true)
            } else {
                (same(&x.winner, b) && same(&x.loser, a)).then_some(false)
            }
        })
    }
}

/// A mod got another name: its answers go with it.
pub fn mod_renamed(home: &Path, from: &str, to: &str) -> Result<(), String> {
    let path = home.join(FILE);
    let Ok(text) = std::fs::read_to_string(&path) else { return Ok(()) };
    let mut all = Beats::read(&text);
    let mut any = false;
    for name in all.0.iter_mut().flat_map(|b| [&mut b.winner, &mut b.loser]).filter(|n| same(n, from)) {
        *name = to.to_string();
        any = true;
    }
    if any { std::fs::write(&path, all.text()).map_err(|e| format!("{}: {e}", path.display())) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_answer_about_two_counts() {
        let mut b = Beats::default();
        b.set("EVE.esp", "CCSP2.esp");
        assert_eq!((b.says("eve.esp", "ccsp2.esp"), b.says("ccsp2.esp", "eve.esp"), b.says("eve.esp", "yup.esm")), (Some(true), Some(false), None));
        b.set("ccsp2.esp", "eve.esp");
        assert_eq!((b.0.len(), b.says("eve.esp", "ccsp2.esp")), (1, Some(false)));
        b.set("A.esp", "a.ESP");
        assert_eq!(b.0.len(), 1);
    }

    #[test]
    fn they_come_back_as_written_and_one_that_is_off_says_nothing() {
        let mut b = Beats::default();
        b.set("A mod", "B mod");
        b.set("C.esp", "D.esp");
        b.0[0].on = false;
        assert_eq!(Beats::read(&b.text()), b);
        assert_eq!((b.says("A mod", "B mod"), b.says("C.esp", "D.esp")), (None, Some(true)));
        assert_eq!(Beats::read("nonsense\n\n"), Beats::default());
    }

    #[test]
    fn a_renamed_mod_keeps_its_answers() {
        let home = std::env::temp_dir().join(format!("nvf-beats-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert!(mod_renamed(&home, "A", "B").is_ok());
        std::fs::write(home.join(FILE), "on\tA mod\tC mod\n").unwrap();
        mod_renamed(&home, "A mod", "Better").unwrap();
        assert_eq!(std::fs::read_to_string(home.join(FILE)).unwrap(), "on\tBetter\tC mod\n");
        let _ = std::fs::remove_dir_all(&home);
    }
}
