//! Mod groups: a few mods of the list under a heading of their own, which folds. A group only
//! says which mods belong together. The list's order stays what decides which mod wins, so a
//! group shows where its mods stand next to each other. Kept in the launcher home, one file for
//! every profile, as the tags are: `mod-order.txt` stays as MO2 has it.

use fnv_install::mod_order::ModLine;

/// The file, in the launcher home.
pub const FILE: &str = "mod-groups.txt";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub name: String,
    pub folded: bool,
    /// Its mods by folder name, compared without case.
    pub mods: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Groups(pub Vec<Group>);

/// Where a group shows: the rows `start..end` of the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub group: usize,
    pub start: usize,
    pub end: usize,
}

impl Groups {
    /// `group<TAB>open|folded<TAB>name`, then a `mod<TAB>name` line for each of its mods.
    pub fn read(text: &str) -> Groups {
        let mut out = Groups::default();
        for line in text.lines() {
            let mut part = line.splitn(3, '\t');
            match (part.next(), part.next(), part.next()) {
                (Some("group"), Some(state), Some(name)) if !name.trim().is_empty() => out.0.push(Group { name: name.trim().to_string(), folded: state == "folded", mods: Vec::new() }),
                (Some("mod"), Some(name), None) if !name.is_empty() && out.of(name).is_none() => {
                    if let Some(group) = out.0.last_mut() {
                        group.mods.push(name.to_string());
                    }
                }
                _ => {}
            }
        }
        out.0.retain(|g| !g.mods.is_empty());
        out
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|g| format!("group\t{}\t{}\n{}", if g.folded { "folded" } else { "open" }, g.name, g.mods.iter().map(|m| format!("mod\t{m}\n")).collect::<String>())).collect()
    }

    /// The group a mod is in.
    pub fn of(&self, name: &str) -> Option<usize> {
        self.0.iter().position(|g| g.mods.iter().any(|m| m.eq_ignore_ascii_case(name)))
    }

    /// Where each group shows in `rows`: the longest stretch of its mods with no other row
    /// between them. A mod of it that stands somewhere else shows there, as any other.
    pub fn runs(&self, rows: &[ModLine]) -> Vec<Run> {
        if self.0.is_empty() {
            return Vec::new();
        }
        let of: Vec<Option<usize>> = rows.iter().map(|r| if r.separator { None } else { self.of(&r.name) }).collect();
        let mut best: Vec<Option<Run>> = vec![None; self.0.len()];
        let mut start = 0;
        while start < of.len() {
            let end = (start..of.len()).find(|&i| of[i] != of[start]).unwrap_or(of.len());
            if let Some(group) = of[start] {
                if best[group].is_none_or(|b| end - start > b.end - b.start) {
                    best[group] = Some(Run { group, start, end });
                }
            }
            start = end;
        }
        let mut out: Vec<Run> = best.into_iter().flatten().collect();
        out.sort_by_key(|r| r.start);
        out
    }

    /// Takes a mod out of its group; a group with none left is gone.
    pub fn take_out(&mut self, name: &str) {
        for group in &mut self.0 {
            group.mods.retain(|m| !m.eq_ignore_ascii_case(name));
        }
        self.0.retain(|g| !g.mods.is_empty());
    }

    /// Puts mods in the group `name`, a new one when there is none by that name, and out of the
    /// ones they were in.
    pub fn put(&mut self, name: &str, mods: &[String]) {
        if !self.0.iter().any(|g| g.name.eq_ignore_ascii_case(name)) {
            self.0.push(Group { name: name.to_string(), ..Group::default() });
        }
        for group in &mut self.0 {
            group.mods.retain(|m| !mods.iter().any(|n| n.eq_ignore_ascii_case(m)));
            if group.name.eq_ignore_ascii_case(name) {
                group.mods.extend(mods.iter().cloned());
            }
        }
        self.0.retain(|g| !g.mods.is_empty());
    }

    /// A mod's folder has another name now.
    pub fn renamed(&mut self, from: &str, to: &str) {
        for m in self.0.iter_mut().flat_map(|g| &mut g.mods).filter(|m| m.eq_ignore_ascii_case(from)) {
            *m = to.to_string();
        }
    }

    /// `rows` with each group that showed in `before` still in one piece, though `now` has other
    /// mods in some: those left in it come together. Not the group `but`.
    pub fn mend(&self, before: &[ModLine], rows: &[ModLine], now: &Groups, but: &str) -> Vec<ModLine> {
        let mut rows = rows.to_vec();
        for run in self.runs(before) {
            let name = &self.0[run.group].name;
            let Some(group) = now.0.iter().find(|g| g.name == *name && !name.eq_ignore_ascii_case(but)) else { continue };
            let left: Vec<String> = before[run.start..run.end].iter().filter(|r| group.mods.iter().any(|m| m.eq_ignore_ascii_case(&r.name))).map(|r| r.name.clone()).collect();
            if let Some(first) = rows.iter().find(|r| !r.separator && left.contains(&r.name)).map(|r| r.name.clone()) {
                rows = gather(&rows, &left, &first);
            }
        }
        rows
    }

    /// `order` (rows by index) with each group that shows in `rows` brought together again, where
    /// its first mod is: a sort moves mods one by one. Not where a locked row would be moved.
    pub fn together(&self, rows: &[ModLine], order: &[usize]) -> Vec<usize> {
        let mut out = order.to_vec();
        for run in self.runs(rows).iter().filter(|r| r.end - r.start > 1) {
            let of = |i: &usize| (run.start..run.end).contains(i);
            let (Some(first), Some(last)) = (out.iter().position(of), out.iter().rposition(of)) else { continue };
            if out[first..=last].iter().any(|&i| rows[i].locked || rows[i].separator) {
                continue;
            }
            let (inside, others): (Vec<usize>, Vec<usize>) = out[first..=last].iter().partition(|i| of(i));
            out.splice(first..=last, inside.into_iter().chain(others));
        }
        out
    }
}

/// `rows` with the mods `names` next to each other, in the order they have, where `first` stands.
/// Any other locked row keeps its place.
pub fn gather(rows: &[ModLine], names: &[String], first: &str) -> Vec<ModLine> {
    let picked = |r: &ModLine| !r.separator && names.iter().any(|n| n.eq_ignore_ascii_case(&r.name));
    let Some(at) = rows.iter().position(|r| !r.separator && r.name.eq_ignore_ascii_case(first)) else { return rows.to_vec() };
    let held = |r: &ModLine| r.locked && !picked(r);
    let free = |part: &[ModLine], want: bool| -> Vec<ModLine> { part.iter().filter(|r| !held(r) && picked(r) == want).cloned().collect() };
    let mut free = free(&rows[..at], false).into_iter().chain(free(rows, true)).chain(free(&rows[at..], false)).collect::<Vec<_>>().into_iter();
    rows.iter().map(|r| if held(r) { r.clone() } else { free.next().unwrap_or_else(|| r.clone()) }).collect()
}

/// `rows` with `start..end` moved to the gap before row `gap`, both as the list is now.
pub fn move_block(rows: &[ModLine], start: usize, end: usize, gap: usize) -> Vec<ModLine> {
    if start >= end || end > rows.len() || (gap >= start && gap <= end) {
        return rows.to_vec();
    }
    let mut moved = rows.to_vec();
    let block: Vec<ModLine> = moved.drain(start..end).collect();
    let at = if gap >= end { gap - block.len() } else { gap }.min(moved.len());
    moved.splice(at..at, block);
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &str) -> Vec<ModLine> {
        names.split(' ').map(|n| match (n.strip_prefix('-'), n.strip_prefix('!')) {
            (Some(name), _) => ModLine::divider(name.to_string()),
            (_, Some(name)) => ModLine { locked: true, ..ModLine::module(name.to_string(), true) },
            _ => ModLine::module(n.to_string(), true),
        }).collect()
    }

    fn names(rows: &[ModLine]) -> String {
        rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(" ")
    }

    fn strings(names: &str) -> Vec<String> {
        names.split(' ').map(str::to_string).collect()
    }

    fn groups(name: &str, mods: &str) -> Groups {
        let mut g = Groups::default();
        g.put(name, &strings(mods));
        g
    }

    #[test]
    fn the_file_reads_back_and_odd_lines_do_no_harm() {
        let mut g = groups("Guns & ammo", "a b");
        g.put("Looks", &strings("c"));
        g.0[1].folded = true;
        assert_eq!(Groups::read(&g.text()), g);
        assert_eq!(Groups::read("mod\tlost\nrubbish\ngroup\topen\t\ngroup\topen\tEmpty\n"), Groups::default());
        // One mod is in one group.
        assert_eq!(Groups::read("group\topen\tA\nmod\tx\ngroup\topen\tB\nmod\tX\nmod\ty\n").0[1].mods, ["y"]);
    }

    #[test]
    fn a_group_shows_where_most_of_its_mods_stand_together() {
        let g = groups("G", "a b c");
        assert_eq!(g.runs(&list("x a B y c")), [Run { group: 0, start: 1, end: 3 }]);
        assert_eq!(g.runs(&list("a -sep b c")), [Run { group: 0, start: 2, end: 4 }], "a separator parts it");
        assert!(g.runs(&list("x y")).is_empty());
    }

    #[test]
    fn grouped_mods_come_together_where_the_first_one_is() {
        assert_eq!(names(&gather(&list("a b c d e"), &strings("e b"), "b")), "a b e c d");
        assert_eq!(names(&gather(&list("a b c d e"), &strings("e b"), "e")), "a c d b e");
        assert_eq!(names(&gather(&list("a b -s c d"), &strings("a d"), "d")), "b s c a d");
        assert_eq!(names(&gather(&list("a !b c d"), &strings("a d"), "a")), "a b d c", "a locked mod keeps its place");
        assert_eq!(names(&gather(&list("a b"), &strings("a"), "gone")), "a b");
    }

    #[test]
    fn a_group_moves_as_one() {
        let rows = list("a b c d e");
        assert_eq!(names(&move_block(&rows, 1, 3, 5)), "a d e b c");
        assert_eq!(names(&move_block(&rows, 3, 5, 0)), "d e a b c");
        for gap in 1..=3 {
            assert_eq!(names(&move_block(&rows, 1, 3, gap)), "a b c d e");
        }
    }

    #[test]
    fn putting_taking_out_and_renaming() {
        let mut g = groups("G", "a b");
        g.put("H", &strings("B c"));
        assert_eq!((g.0[0].mods.join(" "), g.0[1].mods.join(" ")), ("a".into(), "B c".into()));
        g.put("h", &strings("d"));
        assert_eq!(g.0.len(), 2, "names are compared without case");
        g.renamed("C", "Z");
        assert_eq!(g.of("z"), Some(1));
        g.take_out("A");
        assert_eq!(g.0.len(), 1, "an empty group is gone");
    }

    #[test]
    fn a_mod_taken_from_the_middle_leaves_the_others_together() {
        let g = groups("G", "a b c");
        let mut now = g.clone();
        now.take_out("b");
        let rows = list("x a b c y");
        assert_eq!(names(&g.mend(&rows, &rows, &now, "")), "x a c b y");
    }

    #[test]
    fn a_sort_leaves_a_group_together() {
        let g = groups("G", "a b");
        let rows = list("a b c d");
        assert_eq!(g.together(&rows, &[2, 0, 3, 1]), [2, 0, 1, 3]);
        assert_eq!(g.together(&list("a b !c d"), &[0, 3, 2, 1]), [0, 3, 2, 1], "a locked one between them is not moved");
    }
}
