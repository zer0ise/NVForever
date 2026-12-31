//! Plugins the player holds in place in the load order: a locked one keeps its number, whatever
//! is added, removed or moved around it; an anchored one stays at the bottom, the one anchored
//! last the lowest, and brings the plugins that need it. One rule beats both: a plugin stays
//! below its masters, since the game leaves it out otherwise.

use fnv_install::plugins::Masters;
use std::collections::HashMap;

/// The file they are kept in, beside a mod list: in the launcher's home, a profile or a backup.
pub const FILE: &str = "plugin-locks.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pins {
    /// Name and number (the place in the list, from 0).
    locks: Vec<(String, usize)>,
    /// In the order they were anchored: the last is the lowest.
    anchors: Vec<String>,
}

impl Pins {
    /// A line each: `lock`, the number and the name, or `anchor` and the name, in order.
    pub fn read(text: &str) -> Pins {
        let mut out = Pins::default();
        for line in text.lines() {
            let mut part = line.splitn(2, '\t');
            match (part.next(), part.next()) {
                (Some("lock"), Some(rest)) => {
                    if let Some((at, name)) = rest.split_once('\t').and_then(|(at, name)| Some((at.trim().parse().ok()?, name.trim()))) {
                        out.lock(name, at);
                    }
                }
                (Some("anchor"), Some(name)) => out.anchor(name.trim()),
                _ => {}
            }
        }
        out
    }

    pub fn text(&self) -> String {
        let locks = self.locks.iter().map(|(name, at)| format!("lock\t{at}\t{name}\n"));
        locks.chain(self.anchors.iter().map(|name| format!("anchor\t{name}\n"))).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.locks.is_empty() && self.anchors.is_empty()
    }

    /// Each one held, with the number of a locked one.
    pub fn all(&self) -> Vec<(String, Option<usize>)> {
        self.locks.iter().map(|(n, at)| (n.clone(), Some(*at))).chain(self.anchors.iter().map(|n| (n.clone(), None))).collect()
    }

    pub fn locked(&self, name: &str) -> Option<usize> {
        self.locks.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, at)| *at)
    }

    pub fn anchored(&self, name: &str) -> bool {
        self.anchors.iter().any(|n| n.eq_ignore_ascii_case(name))
    }

    pub fn let_go(&mut self, name: &str) {
        self.locks.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        self.anchors.retain(|n| !n.eq_ignore_ascii_case(name));
    }

    /// Holds `name` at number `at`. It is one or the other: an anchor is let go.
    pub fn lock(&mut self, name: &str, at: usize) {
        self.let_go(name);
        if !name.is_empty() {
            self.locks.push((name.to_string(), at));
        }
    }

    pub fn anchor(&mut self, name: &str) {
        self.let_go(name);
        if !name.is_empty() {
            self.anchors.push(name.to_string());
        }
    }

    pub fn any_anchored(&self) -> bool {
        !self.anchors.is_empty()
    }

    /// Anchors `name` just above the first of `below` that is anchored, or at the very bottom.
    pub fn anchor_above(&mut self, name: &str, below: &[String]) {
        self.anchor(name);
        let at = self.anchors.iter().position(|n| below.iter().any(|b| b.eq_ignore_ascii_case(n)));
        if let Some((at, own)) = at.zip(self.anchors.pop()) {
            self.anchors.insert(at, own);
        }
    }

    /// Takes the anchors' order from the list `names`, after one was dragged among them. One
    /// whose plugin is not in the list keeps its place before the rest.
    pub fn order_as<'a>(&mut self, names: impl Iterator<Item = &'a str>) {
        let at: HashMap<String, usize> = names.enumerate().map(|(i, n)| (n.to_ascii_lowercase(), i + 1)).collect();
        self.anchors.sort_by_key(|n| at.get(&n.to_ascii_lowercase()).copied().unwrap_or(0));
    }
}

/// Where the pins put a list.
#[derive(Debug, Default, PartialEq)]
pub struct Settled {
    /// The old places, in the new order.
    pub order: Vec<usize>,
    /// Plugins that came along with an anchored one (lower case), and that one's name.
    pub follows: HashMap<String, String>,
    /// Locked plugins that could not have their number (lower case), and why.
    pub moved: HashMap<String, String>,
}

/// Puts the plugins `names` where `pins` hold them. The others keep their order around them.
pub fn settle(names: &[String], pins: &Pins, masters: &HashMap<String, Masters>) -> Settled {
    let n = names.len();
    let keys: Vec<String> = names.iter().map(|s| s.to_ascii_lowercase()).collect();
    let place: HashMap<&str, usize> = keys.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
    let needs: Vec<Vec<usize>> = keys
        .iter()
        .enumerate()
        .map(|(i, key)| match masters.get(key) {
            Some(Masters::Listed(list)) => list.iter().filter_map(|m| place.get(m.to_ascii_lowercase().as_str()).copied()).filter(|&m| m != i).collect(),
            _ => Vec::new(),
        })
        .collect();
    let mut out = Settled::default();

    let find = |name: &str| place.get(name.to_ascii_lowercase().as_str()).copied();
    let mut locks: Vec<(usize, usize)> = pins.locks.iter().filter_map(|(name, at)| Some((*at, find(name)?))).collect();
    locks.sort_unstable();
    let mut held = vec![false; n];
    for &(_, i) in &locks {
        held[i] = true;
    }
    // The bottom of the list: the anchored ones, each with what needs it under it.
    let mut tail: Vec<usize> = pins.anchors.iter().filter_map(|name| find(name)).collect();
    for &i in &tail {
        held[i] = true;
    }
    let mut brought_by: Vec<Option<usize>> = vec![None; n];
    for &i in &tail {
        brought_by[i] = Some(i);
    }
    // Chains included, so until nothing is added.
    loop {
        let before = tail.len();
        for i in 0..n {
            if held[i] || brought_by[i].is_some() {
                continue;
            }
            // Under the lowest of the ones it needs there.
            let Some(at) = needs[i].iter().filter_map(|m| tail.iter().position(|t| t == m)).max() else { continue };
            brought_by[i] = brought_by[tail[at]];
            // After what is there for the same reason already.
            let under = tail[at + 1..].iter().take_while(|&&t| !held[t]).count();
            tail.insert(at + 1 + under, i);
            if let Some(by) = brought_by[i] {
                out.follows.insert(keys[i].clone(), names[by].clone());
            }
        }
        if tail.len() == before {
            break;
        }
    }

    // A master's bottom is the end of the masters: the other plugins still come after.
    let is_esm = |i: usize| keys[i].ends_with(".esm");
    let (esm_tail, tail): (Vec<usize>, Vec<usize>) = tail.into_iter().partition(|&i| is_esm(i));
    let locked: Vec<bool> = (0..n).map(|i| locks.iter().any(|&(_, l)| l == i)).collect();
    let mut free: Vec<usize> = (0..n).filter(|&i| !locked[i] && brought_by[i].is_none()).collect();
    if !esm_tail.is_empty() {
        let end = free.iter().rposition(|&i| is_esm(i)).map_or(0, |at| at + 1);
        free.splice(end..end, esm_tail);
    }

    // What has to be above what: a pair that is right now stays right, and one with a held
    // plugin in it is put right. Two loose plugins the wrong way round are the player's own.
    let special = |i: usize| locked[i] || brought_by[i].is_some();
    let above: Vec<Vec<usize>> = (0..n).map(|i| needs[i].iter().copied().filter(|&m| m < i || special(i) || special(m)).collect()).collect();
    let mut done = vec![false; n];
    while out.order.len() < n {
        let at = out.order.len();
        let ready = |i: &usize| !done[*i] && above[*i].iter().all(|&m| done[m]);
        let next = locks
            .iter()
            .filter(|(number, _)| *number <= at)
            .map(|(_, i)| *i)
            .find(ready)
            .or_else(|| free.iter().copied().find(ready))
            .or_else(|| locks.iter().map(|(_, i)| *i).find(ready))
            .or_else(|| tail.iter().copied().find(ready))
            // Masters that need each other: no order is right, so the list's own.
            .or_else(|| (0..n).find(|&i| !done[i]));
        let Some(next) = next else { break };
        done[next] = true;
        out.order.push(next);
    }

    let mut now = vec![0; n];
    for (at, &i) in out.order.iter().enumerate() {
        now[i] = at;
    }
    for &(number, i) in locks.iter().filter(|&&(number, i)| now[i] != number) {
        let why = match above[i].iter().filter(|&&m| now[m] >= number).max_by_key(|&&m| now[m]) {
            Some(&m) => format!("It needs {}, so it has to stay below it.", names[m]),
            None if now[i] < number => "There are not enough plugins above it now.".to_string(),
            None => "Another locked plugin or a master is in the way.".to_string(),
        };
        out.moved.insert(keys[i].clone(), why);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list `names` settled, each plugin's masters given as `plugin<master`.
    fn run(names: &[&str], pins: &str, needs: &[&str]) -> (Vec<String>, Settled) {
        let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        let mut masters: HashMap<String, Masters> = HashMap::new();
        for pair in needs {
            let (plugin, master) = pair.split_once('<').unwrap();
            match masters.entry(plugin.to_ascii_lowercase()).or_insert_with(|| Masters::Listed(Vec::new())) {
                Masters::Listed(list) => list.push(master.to_string()),
                _ => unreachable!(),
            }
        }
        let pins = Pins::read(pins);
        let got = settle(&names, &pins, &masters);
        let order: Vec<String> = got.order.iter().map(|&i| names[i].clone()).collect();
        // Settled is settled: a second time moves nothing.
        let again = settle(&order, &pins, &masters);
        assert_eq!(again.order, (0..names.len()).collect::<Vec<_>>(), "{order:?}");
        (order, got)
    }

    #[test]
    fn a_locked_plugin_keeps_its_number_not_its_neighbours() {
        // It was at 2 with two more above it, which are gone.
        assert_eq!(run(&["a", "L", "b", "c"], "lock\t2\tL", &[]).0, ["a", "b", "L", "c"]);
        // One was added above it.
        assert_eq!(run(&["a", "new", "b", "L", "c"], "lock\t2\tl", &[]).0, ["a", "new", "L", "b", "c"]);
        // A list too short: as low as it goes, above the anchored ones.
        let (order, got) = run(&["a", "L", "Z"], "lock\t9\tL\nanchor\tZ", &[]);
        assert_eq!(order, ["a", "L", "Z"]);
        assert!(got.moved["l"].contains("not enough"), "{got:?}");
        assert_eq!(run(&["K", "a", "L", "b"], "lock\t1\tK\nlock\t3\tL", &[]).0, ["a", "K", "b", "L"]);
    }

    #[test]
    fn the_last_anchored_is_the_lowest_and_new_plugins_go_above() {
        assert_eq!(run(&["W", "a", "X", "b"], "anchor\tX\nanchor\tW", &[]).0, ["a", "b", "X", "W"]);
        assert_eq!(run(&["a", "X", "W", "new"], "anchor\tX\nanchor\tW", &[]).0, ["a", "new", "X", "W"]);
        // A plugin that is not in the list any more is waited for, not fallen over.
        assert_eq!(run(&["W", "a"], "anchor\tgone\nanchor\tW\nlock\t0\tgone too", &[]).0, ["a", "W"]);
    }

    #[test]
    fn what_needs_an_anchored_plugin_comes_along() {
        let needs = ["patch<weather", "patch of patch<patch"];
        let (order, got) = run(&["weather", "patch", "a", "patch of patch", "b", "Z"], "anchor\tweather\nanchor\tZ", &needs);
        assert_eq!(order, ["a", "b", "weather", "patch", "patch of patch", "Z"]);
        assert_eq!((got.follows["patch"].as_str(), got.follows["patch of patch"].as_str(), got.follows.len()), ("weather", "weather", 2));
        // Let go, nothing holds them.
        assert!(run(&["a", "weather", "patch", "b"], "", &needs).1.follows.is_empty());
        // One anchored by hand keeps its own place, but never above what it needs.
        assert_eq!(run(&["weather", "patch", "a"], "anchor\tweather\nanchor\tZ\nanchor\tpatch", &needs).0, ["a", "weather", "patch"]);
        assert_eq!(run(&["weather", "patch", "a"], "anchor\tpatch\nanchor\tweather", &needs).0, ["a", "weather", "patch"]);
    }

    #[test]
    fn an_anchored_master_stays_with_the_masters() {
        let (order, _) = run(&["game.esm", "big.esm", "c.esm", "x.esp", "big patch.esp", "y.esp"], "anchor\tbig.esm", &["big patch.esp<big.esm"]);
        assert_eq!(order, ["game.esm", "c.esm", "big.esm", "x.esp", "y.esp", "big patch.esp"]);
    }

    #[test]
    fn masters_beat_a_lock_and_the_reason_is_given() {
        let (order, got) = run(&["p", "a", "m", "b"], "lock\t0\tp", &["p<m"]);
        assert_eq!(order, ["a", "m", "p", "b"]);
        assert_eq!(got.moved["p"], "It needs m, so it has to stay below it.");
        // A plugin that needs a locked one goes under it, and what needs that one after it.
        assert_eq!(run(&["a", "L", "d", "e", "f"], "lock\t3\tL", &["d<L", "e<d"]).0, ["a", "f", "L", "d", "e"]);
        // Two loose plugins the wrong way round are left to the player.
        assert_eq!(run(&["d", "m", "L"], "lock\t2\tL", &["d<m"]).0, ["d", "m", "L"]);
        // Masters that need each other end, in the list's own order.
        assert_eq!(run(&["a", "b"], "anchor\ta\nanchor\tb", &["a<b", "b<a"]).0.len(), 2);
    }

    #[test]
    fn pins_are_kept_and_a_drag_among_the_anchored_counts() {
        let text = "lock\t12\tA b.esp\nanchor\tX.esp\nanchor\tY.esp\n";
        let mut pins = Pins::read(text);
        assert_eq!(pins.text(), text);
        assert_eq!((pins.locked("a B.ESP"), pins.anchored("x.esp"), pins.anchored("a b.esp")), (Some(12), true, false));
        pins.order_as(["y.esp", "q.esp", "x.esp"].into_iter());
        assert_eq!(pins.text(), "lock\t12\tA b.esp\nanchor\tY.esp\nanchor\tX.esp\n");
        // One or the other, and once.
        pins.lock("Y.esp", 3);
        pins.anchor("a b.esp");
        assert_eq!(pins.text(), "lock\t3\tY.esp\nanchor\tX.esp\nanchor\ta b.esp\n");
        assert!(Pins::read("lock\tx\ty\nanchor\nwhat\n\n").is_empty());
    }
}
