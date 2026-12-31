use super::*;
use fnv_esm::raw::visit_records;
use std::path::PathBuf;

fn node(kind: &[u8; 4], id: u32, subs: &[Subrecord]) -> Node {
    Node::Record(made_record(RecordHeader { sig: *kind, data_size: 0, flags: 0, form_id: id, vc_info: 0, form_version: 15, vc_info2: 0 }, subs))
}

fn group(kind: i32, label: [u8; 4], children: Vec<Node>) -> Node {
    Node::Group(Group { header: GroupHeader { size: 0, label, group_type: kind, stamp: 0, unknown1: 0, version: 0, unknown2: 0 }, children, offset: 0 })
}

fn top(kind: &[u8; 4], children: Vec<Node>) -> Node {
    group(group_type::TOP, *kind, children)
}

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("nvf-xpatch-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn plugin(&self, name: &str, masters: &[&str], body: Vec<Node>) -> Source {
        let mut subs = vec![sub(b"HEDR", [1.34f32.to_le_bytes(), 0u32.to_le_bytes(), 0x800u32.to_le_bytes()].concat())];
        for m in masters {
            subs.push(sub(b"MAST", zero_ended(m)));
            subs.push(sub(b"DATA", vec![0; 8]));
        }
        let mut all = vec![node(b"TES4", 0, &subs)];
        all.extend(body);
        let mut bytes = Vec::new();
        write_nodes(&all, &mut bytes);
        self.file(name, &bytes)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> Source {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        Source { name: name.to_lowercase(), path, own: name == "FalloutNV.esm", last: false }
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(sig: &[u8; 4], t: &str) -> Subrecord {
    sub(sig, zero_ended(t))
}

fn weapon(id: u32, name: &str, script: u32) -> Node {
    node(b"WEAP", id, &[text(b"EDID", "Gun"), text(b"FULL", name), sub(b"SCRI", script.to_le_bytes().to_vec())])
}

fn entry(level: u16, id: u32) -> Subrecord {
    sub(b"LVLO", [&level.to_le_bytes()[..], &[0, 0], &id.to_le_bytes(), &1u16.to_le_bytes(), &[0, 0]].concat())
}

fn leveled(id: u32, entries: &[(u16, u32)]) -> Node {
    let mut subs = vec![text(b"EDID", "List"), sub(b"LVLD", vec![0]), sub(b"LVLF", vec![0])];
    subs.extend(entries.iter().map(|(l, i)| entry(*l, *i)));
    node(b"LVLI", id, &subs)
}

/// Each record of a plugin: its number and fields.
fn read(bytes: &[u8]) -> BTreeMap<u32, Vec<Subrecord>> {
    let plugin = fnv_esm::Plugin::parse(bytes, String::new()).unwrap();
    let mut out = BTreeMap::new();
    visit_records(&plugin.nodes[1..], &mut |r, _| {
        out.insert(r.header.form_id, r.subrecords().unwrap());
    });
    out
}

fn get(subs: &[Subrecord], sig: &[u8; 4]) -> Vec<Vec<u8>> {
    subs.iter().filter(|s| s.sig == *sig).map(|s| s.data.clone()).collect()
}

const BASE: &[&str] = &["FalloutNV.esm"];

#[test]
fn each_ones_change_is_kept_and_a_link_gets_its_new_number() {
    let dir = Dir::new("both");
    let list = vec![
        dir.plugin("FalloutNV.esm", &[], vec![top(b"WEAP", vec![weapon(0x900, "Rifle", 0x901), weapon(0x910, "Pistol", 0x901)])]),
        dir.plugin("Lib.esm", BASE, vec![top(b"SCPT", vec![node(b"SCPT", 0x0100_0A00, &[text(b"EDID", "S")])])]),
        dir.plugin("Unused.esp", BASE, Vec::new()),
        dir.plugin("Scripts.esp", &["FalloutNV.esm", "Lib.esm"], vec![top(b"WEAP", vec![weapon(0x900, "Rifle", 0x0100_0A00), weapon(0x910, "Pistol", 0x902)])]),
        dir.plugin("Names.esp", BASE, vec![top(b"WEAP", vec![weapon(0x900, "Long rifle", 0x901)])]),
    ];
    let loaded = load(list, &[]).unwrap();
    let plan = loaded.plan(&Beats::default(), &Picks::default(), &HashSet::new());
    // The pistol is changed by one alone, who has it already.
    assert_eq!((plan.records(&loaded, None), plan.counts.back, plan.questions.len()), (1, 1, 0));
    let out = loaded.write(&plan, None, None, "test").unwrap();
    assert_eq!(out.masters, ["FalloutNV.esm", "Lib.esm", "Scripts.esp", "Names.esp"][..2].to_vec());
    let rifle = &read(&out.bytes)[&0x900];
    assert_eq!(rifle.iter().map(|s| s.sig).collect::<Vec<_>>(), [*b"EDID", *b"FULL", *b"SCRI"]);
    assert_eq!((get(rifle, b"FULL"), get(rifle, b"SCRI")), (vec![zero_ended("Long rifle")], vec![0x0100_0A00u32.to_le_bytes().to_vec()]));
    assert_eq!(plan.records(&loaded, Some((3, 4))), 1);
    assert_eq!(plan.records(&loaded, Some((1, 4))), 0);
}

#[test]
fn lists_are_put_together_and_the_same_thing_twice_is_a_question() {
    let dir = Dir::new("lists");
    let list = |b: &[(u16, u32)]| {
        vec![
            dir.plugin("FalloutNV.esm", &[], vec![top(b"LVLI", vec![leveled(0x900, &[(1, 0xA01), (1, 0xA02)])])]),
            dir.plugin("A.esp", BASE, vec![top(b"LVLI", vec![leveled(0x900, &[(1, 0xA01), (1, 0xA02), (5, 0xA03)])])]),
            dir.plugin("B.esp", BASE, vec![top(b"LVLI", vec![leveled(0x900, b)])]),
        ]
    };
    let loaded = load(list(&[(1, 0xA02), (2, 0xA04)]), &[]).unwrap();
    let plan = loaded.plan(&Beats::default(), &Picks::default(), &HashSet::new());
    assert_eq!((plan.counts.lists, plan.questions.len()), (1, 0));
    let out = loaded.write(&plan, None, None, "").unwrap();
    let got = get(&read(&out.bytes)[&0x900], b"LVLO");
    assert_eq!(got, [entry(1, 0xA02).data, entry(2, 0xA04).data, entry(5, 0xA03).data]);
    // Both put in the same thing at another level.
    let loaded = load(list(&[(1, 0xA01), (1, 0xA02), (9, 0xA03)]), &[]).unwrap();
    let plan = loaded.plan(&Beats::default(), &Picks::default(), &HashSet::new());
    assert_eq!((plan.counts.lists, plan.questions.len()), (0, 1));
}

#[test]
fn an_answer_settles_a_question_and_a_fix_gives_way() {
    let dir = Dir::new("answers");
    let list = vec![
        dir.plugin("FalloutNV.esm", &[], vec![top(b"WEAP", vec![weapon(0x900, "Rifle", 0x901)])]),
        dir.plugin("Fixes.esm", BASE, vec![top(b"WEAP", vec![weapon(0x900, "Rifle fixed", 0x901)])]),
        dir.plugin("A.esp", BASE, vec![top(b"WEAP", vec![weapon(0x900, "A rifle", 0x901)])]),
        dir.plugin("B.esp", BASE, vec![top(b"WEAP", vec![weapon(0x900, "B rifle", 0x901)])]),
    ];
    let loaded = load(list, &[]).unwrap();
    let fixes = HashSet::from([1]);
    let (mut beats, mut picks) = (Beats::default(), Picks::default());
    let plan = loaded.plan(&beats, &picks, &fixes);
    let q = &plan.questions[0];
    assert_eq!((q.who.clone(), q.now, q.answered, q.record.as_str()), (vec![2, 3], 1, false, "WEAP Gun"));
    assert_eq!(q.wants, ["A rifle", "B rifle"]);
    assert_eq!(plan.records(&loaded, None), 0);
    beats.set("A.esp", "B.esp");
    beats.set("A.esp", "Fixes.esm");
    let plan = loaded.plan(&beats, &picks, &fixes);
    assert!(plan.questions[0].answered);
    let name = |plan: &Plan| get(&read(&loaded.write(plan, None, None, "").unwrap().bytes)[&0x900], b"FULL");
    assert_eq!(name(&plan), [zero_ended("A rifle")]);
    // One value by itself comes before that.
    picks.0.insert(("falloutnv.esm".into(), 0x900, "FULL".into()), "fixes.esm".into());
    assert_eq!(name(&loaded.plan(&beats, &picks, &fixes)), [zero_ended("Rifle fixed")]);
    assert_eq!(Picks::read(&picks.text()), picks);
}

#[test]
fn one_that_needs_the_other_means_what_it_has() {
    let dir = Dir::new("needs");
    let list = |masters: &[&str]| {
        vec![
            dir.plugin("FalloutNV.esm", &[], vec![top(b"WEAP", vec![weapon(0x900, "Rifle", 0x901)])]),
            dir.plugin("A.esp", BASE, vec![top(b"WEAP", vec![weapon(0x900, "A rifle", 0x901)])]),
            dir.plugin("B.esp", masters, vec![top(b"WEAP", vec![weapon(0x900, "Rifle", 0x902)])]),
        ]
    };
    let records = |l| {
        let loaded = load(l, &[]).unwrap();
        loaded.plan(&Beats::default(), &Picks::default(), &HashSet::new()).records(&loaded, None)
    };
    assert_eq!(records(list(BASE)), 1);
    assert_eq!(records(list(&["FalloutNV.esm", "A.esp"])), 0);
}

fn placed(id: u32, x: f32, scale: f32) -> Node {
    let data: Vec<u8> = [x, 0.0, 0.0, 0.0, 0.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
    node(b"REFR", id, &[sub(b"NAME", 0x901u32.to_le_bytes().to_vec()), sub(b"XSCL", scale.to_le_bytes().to_vec()), sub(b"DATA", data)])
}

fn world(cell_name: &str, refs: Vec<Node>) -> Vec<Node> {
    let id = |v: u32| v.to_le_bytes();
    let cell = node(b"CELL", 0xB00, &[text(b"EDID", "Cell"), text(b"FULL", cell_name)]);
    let inside = group(group_type::CELL_CHILDREN, id(0xB00), vec![group(group_type::CELL_TEMPORARY_CHILDREN, id(0xB00), refs)]);
    vec![top(b"CELL", vec![group(group_type::INTERIOR_CELL_BLOCK, [0; 4], vec![group(group_type::INTERIOR_CELL_SUBBLOCK, [0; 4], vec![cell, inside])])])]
}

#[test]
fn a_placed_thing_goes_into_its_cell_and_a_patch_of_the_players_is_only_added_to() {
    let dir = Dir::new("cells");
    let mut list = vec![
        dir.plugin("FalloutNV.esm", &[], world("Shop", vec![placed(0xC01, 1.0, 1.0), placed(0xC02, 1.0, 1.0)])),
        dir.plugin("Moves.esp", BASE, world("Better shop", vec![placed(0xC01, 50.0, 1.0), placed(0xC02, 60.0, 1.0)])),
        dir.plugin("Sizes.esp", BASE, world("Shop", vec![placed(0xC01, 1.0, 2.0), placed(0xC02, 1.0, 3.0)])),
    ];
    let loaded = load(list.clone(), &[]).unwrap();
    let plan = loaded.plan(&Beats::default(), &Picks::default(), &HashSet::new());
    assert_eq!((plan.records(&loaded, None), plan.counts.back), (3, 3));
    let out = loaded.write(&plan, None, None, "").unwrap();
    let all = read(&out.bytes);
    assert_eq!(get(&all[&0xB00], b"FULL"), [zero_ended("Better shop")]);
    assert_eq!((get(&all[&0xC01], b"XSCL")[0].clone(), get(&all[&0xC01], b"DATA")[0][..4].to_vec()), (2.0f32.to_le_bytes().to_vec(), 50.0f32.to_le_bytes().to_vec()));
    // The cell stands right before what is in it, and the count in the header is right.
    let plugin = fnv_esm::Plugin::parse(&out.bytes, String::new()).unwrap();
    assert_eq!(count(&plugin.nodes[1..]), 3 + 5);

    // A patch of the player's, which has the first of them already.
    let mine = dir.plugin("Mine.esp", BASE, world("My shop", vec![placed(0xC01, 7.0, 7.0)]));
    let bytes = std::fs::read(&mine.path).unwrap();
    let one = loaded.write(&plan, None, Some(&Target { bytes: &bytes, made: None }), "").unwrap();
    assert_eq!((one.kept, one.records.len()), (2, 1));
    let all = read(&one.bytes);
    assert_eq!((get(&all[&0xB00], b"FULL"), get(&all[&0xC01], b"XSCL")), (vec![zero_ended("My shop")], vec![7.0f32.to_le_bytes().to_vec()]));
    assert_eq!(get(&all[&0xC02], b"XSCL"), [3.0f32.to_le_bytes().to_vec()]);

    // Again, after one of the mods changed: only what came from here is made anew.
    list[2] = dir.plugin("Sizes.esp", BASE, world("Shop", vec![placed(0xC01, 1.0, 2.0), placed(0xC02, 1.0, 4.0)]));
    let loaded = load(list, &[]).unwrap();
    let plan = loaded.plan(&Beats::default(), &Picks::default(), &HashSet::new());
    let made = Made { owner: "Mine".into(), whole: false, records: one.records.clone() };
    let two = loaded.write(&plan, None, Some(&Target { bytes: &one.bytes, made: Some(&made) }), "").unwrap();
    assert_eq!((two.kept, two.records.len()), (2, 1));
    assert_eq!(get(&read(&two.bytes)[&0xC02], b"XSCL"), [4.0f32.to_le_bytes().to_vec()]);
    // Without that memory it's the player's, and stays.
    let three = loaded.write(&plan, None, Some(&Target { bytes: &one.bytes, made: None }), "").unwrap();
    assert_eq!((three.kept, get(&read(&three.bytes)[&0xC02], b"XSCL")), (3, vec![3.0f32.to_le_bytes().to_vec()]));
}

#[test]
fn what_the_player_keeps_below_is_theirs() {
    let dir = Dir::new("after");
    let list = vec![
        dir.plugin("FalloutNV.esm", &[], vec![top(b"WEAP", vec![weapon(0x900, "Rifle", 0x901)])]),
        dir.plugin("A.esp", BASE, vec![top(b"WEAP", vec![weapon(0x900, "A rifle", 0x901)])]),
        dir.plugin("B.esp", BASE, vec![top(b"WEAP", vec![weapon(0x900, "Rifle", 0x902)])]),
    ];
    let mine = dir.plugin("Mine.esp", BASE, vec![top(b"WEAP", vec![weapon(0x900, "My rifle", 0x901)])]);
    let loaded = load(list, &[mine]).unwrap();
    let plan = loaded.plan(&Beats::default(), &Picks::default(), &HashSet::new());
    assert_eq!((loaded.covered, plan.records(&loaded, None)), (1, 0));
}

#[test]
fn a_race_is_told_apart_piece_by_piece() {
    let race = |male_hand: &str, female_hand: &str, hairs: &[u32]| {
        let hand = |m: &str| [sub(b"INDX", 0u32.to_le_bytes().to_vec()), text(b"MODL", m)];
        let mut subs = vec![text(b"EDID", "Race"), sub(b"NAM0", vec![]), sub(b"MNAM", vec![]), sub(b"FNAM", vec![]), sub(b"NAM1", vec![]), sub(b"MNAM", vec![])];
        subs.extend(hand(male_hand));
        subs.push(sub(b"FNAM", vec![]));
        subs.extend(hand(female_hand));
        subs.push(sub(b"HNAM", hairs.iter().flat_map(|h| h.to_le_bytes()).collect::<Vec<u8>>()));
        vec![top(b"RACE", vec![node(b"RACE", 0x900, &subs)])]
    };
    let dir = Dir::new("race");
    let list = vec![
        dir.plugin("FalloutNV.esm", &[], race("m", "f", &[0xA01])),
        dir.plugin("Male.esp", BASE, race("better m", "f", &[0xA01, 0xA02])),
        dir.plugin("Female.esp", BASE, race("m", "better f", &[0xA01, 0xA03])),
        dir.plugin("Scar.esp", BASE, race("m", "f", &[0xA01])),
    ];
    let loaded = load(list, &[]).unwrap();
    let plan = loaded.plan(&Beats::default(), &Picks::default(), &HashSet::new());
    assert!(plan.questions.is_empty(), "{:?}", plan.questions);
    let out = read(&loaded.write(&plan, None, None, "").unwrap().bytes);
    let race = &out[&0x900];
    assert_eq!(get(race, b"MODL"), [zero_ended("better m"), zero_ended("better f")]);
    assert_eq!(get(race, b"HNAM"), [[0xA01u32, 0xA02, 0xA03].iter().flat_map(|h| h.to_le_bytes()).collect::<Vec<u8>>()]);
    assert_eq!(race.iter().map(|s| s.sig).filter(|s| s == b"INDX" || s == b"MODL").count(), 4);
}

/// Makes the patch for a real list: `NVF_XPATCH_LIST` names a file with a line for each plugin, its
/// path, after `*` for one kept below the patch and `!` for one that mends the game. It is
/// written to `NVF_XPATCH_OUT`; `NVF_XPATCH_INTO` is a plugin to add it to.
#[test]
#[ignore = "needs a real list"]
fn of_a_real_list() {
    let var = |n: &str| std::env::var(n).ok();
    let text = std::fs::read_to_string(var("NVF_XPATCH_LIST").unwrap()).unwrap();
    let source = |l: &str| {
        let path = PathBuf::from(l.trim_start_matches(['*', '!']));
        let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
        Source { own: fnv_install::plugins::is_base_game_plugin(&name), name, path, last: l.starts_with('*') }
    };
    let (after, list): (Vec<Source>, Vec<Source>) = text.lines().map(source).partition(|s| s.last);
    let fixes: HashSet<usize> = text.lines().filter(|l| !l.starts_with('*')).enumerate().filter(|(_, l)| l.starts_with('!')).map(|(i, _)| i).collect();
    let t = std::time::Instant::now();
    let loaded = load(list, &after).unwrap();
    println!("read in {:?}; {} covered, {} unread", t.elapsed(), loaded.covered, loaded.unread);
    let t = std::time::Instant::now();
    let plan = loaded.plan(&Beats::default(), &Picks::default(), &fixes);
    println!("planned in {:?}: {:?}, {} questions, {} records, left {:?}", t.elapsed(), plan.counts, plan.questions.len(), plan.records(&loaded, None), plan.left);
    for q in &plan.questions {
        println!("Q {} | {} | {}", q.record, q.field, q.who.iter().zip(&q.wants).map(|(w, x)| format!("{}: {x}", loaded.file(*w))).collect::<Vec<_>>().join(" | "));
    }
    let into = var("NVF_XPATCH_INTO").map(|p| std::fs::read(p).unwrap());
    let target = into.as_ref().map(|b| Target { bytes: b, made: None });
    let t = std::time::Instant::now();
    let out = loaded.write(&plan, None, target.as_ref(), "Made by xPatch.").unwrap();
    println!("written in {:?}: {} bytes, {} records, {} kept, {} masters", t.elapsed(), out.bytes.len(), out.records.len(), out.kept, out.masters.len());
    std::fs::write(var("NVF_XPATCH_OUT").unwrap(), out.bytes).unwrap();
}
