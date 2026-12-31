//! Sorting the mod list and the load order by what each mod is: its tags. Not a list of known
//! mods, so it knows no exceptions, and every change of a winner comes with its reason.
//!
//! - A mod goes by whichever of its tags comes latest in the rules, which the player can change.
//! - When two share files or records and one is for something (weather, a patch), the rules'
//!   order says which wins. What kind of files a mod has does not say so by itself: a gun's own
//!   animations and an animation pack are both right in some list.
//! - Of any other two plugins, the order that puts fewer changed values back to the original is
//!   the better one (`crate::values`).
//! - Else the much smaller one may be meant to win, since it is made for less. That is only
//!   pointed out.
//! - What the player said about two of them (`crate::beats`) comes before all of this.
//! - Else the order stays the player's own.
//! - A plugin always stays below the ones it needs.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

use crate::mod_types::TYPES;

/// The file the rules are kept in, in the launcher's home. No file: the defaults.
pub const FILE: &str = "sort-rules.txt";

/// Stands for every mod with none of the tags in the rules.
pub const OTHER: &str = "*";

/// A big patch that mends the game itself. Every other mod is to win over it, whatever else it is.
const FIXES: &str = "fixes";

/// Top of the list to its bottom, where a mod wins.
const DEFAULTS: &[&str] = &[FIXES, "script", OTHER, "ui", "sound", "video", "animation", "texture", "model", "gameplay", "creature", "people", "armour", "weapon", "place", "lighting", "weather", "patch"];

/// How many times smaller the smaller one is, at least, before it is pointed out.
const MUCH: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rules {
    /// In lower case, top first. [`OTHER`] is always one of them.
    pub tags: Vec<String>,
    /// Whether the much smaller of two that clash is pointed out.
    pub small: bool,
    /// Whether the kinds' order counts at all.
    pub kinds: bool,
    /// Whether plugins are held against the original, value by value.
    pub values: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self { tags: DEFAULTS.iter().map(ToString::to_string).collect(), small: true, kinds: true, values: true }
    }
}

impl Rules {
    pub fn read(text: &str) -> Rules {
        let mut out = Rules { tags: Vec::new(), ..Rules::default() };
        for line in text.lines().map(|l| l.trim_start_matches('\u{feff}').trim().to_lowercase()).filter(|l| !l.is_empty()) {
            match line.split_once('=') {
                Some(("smaller", on)) => out.small = on != "0",
                Some(("kinds", on)) => out.kinds = on != "0",
                Some(("values", on)) => out.values = on != "0",
                _ if !out.tags.contains(&line) => out.tags.push(line),
                _ => {}
            }
        }
        if out.tags.is_empty() {
            out.tags = Rules::default().tags;
        }
        if !out.tags.iter().any(|t| t == OTHER) {
            out.tags.insert(0, OTHER.into());
        }
        out
    }

    pub fn text(&self) -> String {
        format!("smaller={}\nkinds={}\nvalues={}\n{}\n", u8::from(self.small), u8::from(self.kinds), u8::from(self.values), self.tags.join("\n"))
    }

    fn place(&self, tag: &str) -> Option<usize> {
        self.tags.iter().position(|t| t.eq_ignore_ascii_case(tag))
    }

    /// Where a mod with these tags goes: at its latest one, but for one that fixes the game.
    pub fn rank<'a>(&self, tags: impl IntoIterator<Item = &'a str>) -> usize {
        if !self.kinds {
            return self.place(OTHER).unwrap_or(0);
        }
        let tags: Vec<&str> = tags.into_iter().collect();
        if let (true, Some(at)) = (tags.iter().any(|t| t.eq_ignore_ascii_case(FIXES)), self.place(FIXES)) {
            return at;
        }
        tags.into_iter().filter_map(|t| self.place(t)).max().or_else(|| self.place(OTHER)).unwrap_or(0)
    }
}

/// One mod or plugin, as a clash sees it.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    /// Its kind's place in the rules.
    pub kind: usize,
    /// How much it has: files, or records it changes.
    pub size: usize,
}

/// What an order of two plugins costs, in values that one of them changed: `above`, how many of
/// the upper one's go back to the original as they stand; `below`, how many of the lower one's
/// would the other way round; `both`, how many the two changed to different things.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub above: usize,
    pub below: usize,
    pub both: usize,
}

impl Cost {
    /// Neither order loses anything.
    pub fn harmless(self) -> bool {
        self == Cost::default()
    }

    pub fn values(self) -> usize {
        self.above + self.below + self.both
    }
}

/// Two that share something: `above` is over `below` now, so `below` wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clash {
    pub above: usize,
    pub below: usize,
    pub count: usize,
    /// When their values were held against each other.
    pub cost: Option<Cost>,
}

/// What the rules say about a clash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It is right as it is, or nothing tells.
    Stay,
    /// The other one should win, by the kinds' order.
    Turn,
    /// The other one is much smaller: it may be meant to win.
    Look,
}

impl Rules {
    /// Whether the order of these two kinds says who wins: one is for something, or the player
    /// has put them the other way round than they came.
    fn decides(&self, a: usize, b: usize) -> bool {
        let says = |tag: &str| tag != OTHER && !TYPES.contains(&tag);
        let (Some(ta), Some(tb)) = (self.tags.get(a), self.tags.get(b)) else { return false };
        let came = |tag: &str| DEFAULTS.iter().position(|d| *d == tag);
        says(ta) || says(tb) || came(ta).zip(came(tb)).is_some_and(|(x, y)| (x < y) != (a < b))
    }

    pub fn verdict(&self, above: Item, below: Item) -> Verdict {
        if above.kind != below.kind && self.decides(above.kind, below.kind) {
            return if above.kind > below.kind { Verdict::Turn } else { Verdict::Stay };
        }
        if self.small && above.size.max(1) * MUCH <= below.size { Verdict::Look } else { Verdict::Stay }
    }
}

/// What a verdict goes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The player's own answer.
    Said,
    Kinds,
    Values,
    Small,
}

impl Rules {
    /// The verdict on a clash with everything known about it. `said`: whether the player wants the
    /// upper one to win.
    pub fn judge(&self, above: Item, below: Item, cost: Option<Cost>, said: Option<bool>) -> (Verdict, Reason) {
        if let Some(above_wins) = said {
            return (if above_wins { Verdict::Turn } else { Verdict::Stay }, Reason::Said);
        }
        let cost = cost.filter(|_| self.values);
        if cost.is_some_and(Cost::harmless) {
            return (Verdict::Stay, Reason::Values);
        }
        if above.kind != below.kind && self.decides(above.kind, below.kind) {
            return (self.verdict(above, below), Reason::Kinds);
        }
        match cost {
            // What the two disagree on changes hands too, which is not for a count to decide.
            Some(c) if c.above > c.below => (if c.above - c.below > c.both { Verdict::Turn } else { Verdict::Look }, Reason::Values),
            Some(c) if c.both == 0 => (Verdict::Stay, Reason::Values),
            _ => (self.verdict(above, below), Reason::Small),
        }
    }
}

/// The new order, as the old places: by `ranks`, and as now among those of one rank. `over`:
/// pairs (above, below) that clash, as they are to be. `needs`: pairs (what is needed, what needs
/// it), which hold whatever the others say.
pub fn sort(ranks: &[usize], over: &[(usize, usize)], needs: &[(usize, usize)]) -> Vec<usize> {
    let n = ranks.len();
    let mut under: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut waits = vec![0usize; n];
    let mut must: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(above, below) in needs.iter().chain(over).filter(|(a, b)| a != b) {
        under[above].push(below);
        waits[below] += 1;
    }
    for &(above, below) in needs.iter().filter(|(a, b)| a != b) {
        must[below].push(above);
    }
    let mut ready: BinaryHeap<Reverse<(usize, usize)>> = (0..n).filter(|&i| waits[i] == 0).map(|i| Reverse((ranks[i], i))).collect();
    let mut done = vec![false; n];
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let next = match ready.pop() {
            Some(Reverse((_, i))) if done[i] => continue,
            Some(Reverse((_, i))) => i,
            // Clashes in a ring, or plugins that need each other: the first whose needs are met.
            None => {
                let left = || (0..n).filter(|&i| !done[i]);
                let met = left().filter(|&i| must[i].iter().all(|&m| done[m])).min_by_key(|&i| (ranks[i], i));
                match met.or_else(|| left().next()) {
                    Some(i) => i,
                    None => break,
                }
            }
        };
        done[next] = true;
        out.push(next);
        for &i in &under[next] {
            waits[i] -= 1;
            if waits[i] == 0 && !done[i] {
                ready.push(Reverse((ranks[i], i)));
            }
        }
    }
    out
}

/// `order` with the ones in `held` (places) kept at the number they have: the rest fill the
/// places around them.
pub fn around(order: &[usize], held: &HashSet<usize>) -> Vec<usize> {
    let mut free = order.iter().copied().filter(|i| !held.contains(i));
    (0..order.len()).filter_map(|at| if held.contains(&at) { Some(at) } else { free.next() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mod_goes_by_the_latest_of_its_tags() {
        let r = Rules::default();
        assert_eq!(r.rank(["texture", "script"]), r.rank(["texture"]));
        assert_eq!(r.rank(["Weather", "texture"]), r.rank(["weather"]));
        assert!(r.rank(["script"]) < r.rank(["texture"]) && r.rank(["texture"]) < r.rank(["patch"]));
        assert_eq!(r.rank(["my own tag"]), r.rank([]));
        assert_eq!(r.rank(["texture", "fixes"]), 0);
        assert_eq!(r.rank([]), r.rank([OTHER]));
    }

    #[test]
    fn the_players_rules_come_back_as_written() {
        let mut r = Rules::default();
        assert_eq!(Rules::read(&r.text()), r);
        r.tags.retain(|t| t != "script");
        r.tags.push("script".into());
        (r.small, r.kinds, r.values) = (false, false, false);
        assert_eq!(Rules::read(&r.text()), r);
        // An empty or broken file is the defaults, and "everything else" always has a place.
        assert_eq!(Rules::read(""), Rules::default());
        assert_eq!(Rules::read("Texture\ntexture\n\n").tags, [OTHER, "texture"]);
    }

    #[test]
    fn kinds_go_in_order_and_the_rest_stays() {
        assert_eq!(sort(&[2, 1, 2, 0, 1], &[], &[]), [3, 1, 4, 0, 2]);
        assert_eq!(sort(&[0; 4], &[], &[]), [0, 1, 2, 3]);
        // A clash holds two whatever their ranks.
        assert_eq!(sort(&[2, 1], &[(0, 1)], &[]), [0, 1]);
    }

    #[test]
    fn what_a_mod_is_for_decides_and_its_files_do_not() {
        let mut r = Rules::default();
        let of = |r: &Rules, tag: &str, size: usize| Item { kind: r.rank([tag]), size };
        assert_eq!(r.verdict(of(&r, "patch", 9), of(&r, "model", 9)), Verdict::Turn);
        assert_eq!(r.verdict(of(&r, "model", 9), of(&r, "patch", 9)), Verdict::Stay);
        assert_eq!(r.verdict(of(&r, "weather", 9), of(&r, "lighting", 9)), Verdict::Turn);
        assert_eq!(r.verdict(of(&r, "model", 9), of(&r, "animation", 9)), Verdict::Stay);
        // Unless the player turned those two round.
        let (a, b) = (r.rank(["animation"]), r.rank(["model"]));
        r.tags.swap(a, b);
        assert_eq!(r.verdict(of(&r, "animation", 9), of(&r, "model", 9)), Verdict::Turn);
    }

    #[test]
    fn a_much_smaller_one_is_only_pointed_out() {
        let mut r = Rules::default();
        let of = |size: usize| Item { kind: 0, size };
        assert_eq!(r.verdict(of(10), of(1000)), Verdict::Look);
        assert_eq!(r.verdict(of(1000), of(10)), Verdict::Stay);
        assert_eq!(r.verdict(of(300), of(1000)), Verdict::Stay);
        r.small = false;
        assert_eq!(r.verdict(of(10), of(1000)), Verdict::Stay);
    }

    #[test]
    fn the_players_word_comes_first_then_the_kinds_then_the_values() {
        let mut r = Rules::default();
        let of = |r: &Rules, tag: &str| Item { kind: r.rank([tag]), size: 9 };
        let (model, patch) = (of(&r, "model"), of(&r, "patch"));
        let cost = |above, below, both| Some(Cost { above, below, both });
        assert_eq!(r.judge(patch, model, cost(0, 90, 0), Some(false)), (Verdict::Stay, Reason::Said));
        assert_eq!(r.judge(model, patch, cost(0, 90, 0), Some(true)), (Verdict::Turn, Reason::Said));
        assert_eq!(r.judge(patch, model, cost(1, 90, 0), None), (Verdict::Turn, Reason::Kinds));
        // Where no order loses anything there is nothing to turn.
        assert_eq!(r.judge(patch, model, cost(0, 0, 0), None).0, Verdict::Stay);
        // The same kind: the order that loses less, and only a hint when much else would change.
        assert_eq!(r.judge(model, model, cost(87, 13, 4), None), (Verdict::Turn, Reason::Values));
        assert_eq!(r.judge(model, model, cost(87, 13, 200), None), (Verdict::Look, Reason::Values));
        assert_eq!(r.judge(model, model, cost(13, 87, 4), None).0, Verdict::Stay);
        // A small one that loses nothing where it is needs no hint.
        let (small, big) = (Item { kind: 0, size: 2 }, Item { kind: 0, size: 900 });
        assert_eq!(r.judge(small, big, cost(0, 5, 0), None).0, Verdict::Stay);
        assert_eq!(r.judge(small, big, cost(0, 5, 2), None), (Verdict::Look, Reason::Small));
        r.values = false;
        assert_eq!(r.judge(model, model, cost(87, 13, 0), None).0, Verdict::Stay);
        r.kinds = false;
        assert_eq!(r.rank(["patch"]), r.rank(["model"]));
    }

    #[test]
    fn what_a_plugin_needs_beats_every_rule() {
        // The patch's kind is late, but the weather needs it.
        assert_eq!(sort(&[1, 9], &[], &[(1, 0)]), [1, 0]);
        // A clash that wants it the other way does not get it.
        assert_eq!(sort(&[1, 9], &[(0, 1)], &[(1, 0)]), [1, 0]);
    }

    #[test]
    fn a_ring_still_gives_every_mod_a_place() {
        let mut order = sort(&[0, 0, 0], &[], &[(0, 1), (1, 2), (2, 0)]);
        order.sort_unstable();
        assert_eq!(order, [0, 1, 2]);
    }

    #[test]
    fn sorting_twice_changes_nothing_more() {
        // A few hundred from a fixed row of numbers, with pairs held to each other.
        let mut seed = 7usize;
        let mut next = |most: usize| {
            seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
            seed / 1024 % most
        };
        let ranks: Vec<usize> = (0..300).map(|_| next(12)).collect();
        let pairs: Vec<(usize, usize)> = (0..200).map(|_| (next(300), next(300))).filter(|(a, b)| a < b).collect();
        let first = sort(&ranks, &pairs, &[]);
        let now = |i: usize| first.iter().position(|&o| o == i).unwrap();
        assert!(pairs.iter().all(|&(a, b)| now(a) < now(b)));
        let sorted: Vec<usize> = first.iter().map(|&i| ranks[i]).collect();
        let held: Vec<(usize, usize)> = pairs.iter().map(|&(a, b)| (now(a), now(b))).collect();
        assert_eq!(sort(&sorted, &held, &[]), (0..300).collect::<Vec<_>>());
    }

    #[test]
    fn a_held_one_keeps_its_number() {
        assert_eq!(around(&[2, 0, 1, 3], &HashSet::from([0])), [0, 2, 1, 3]);
        assert_eq!(around(&[2, 0, 1, 3], &HashSet::new()), [2, 0, 1, 3]);
    }
}
