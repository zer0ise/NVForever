//! A topic with a name but no line of its own, reached only through a line it shares
//! (INFC / INFX, "Shared Infos", dialogue.md §1.2), offered in the topic list after an
//! answer adds it (#10550). The shape of Veronica's first talk at the 188, with our own ids
//! and texts [observed: p168na-p168nd, FalloutNV.esm]:
//!
//! - her question offers a yes (Say Once) and a refusal;
//! - the refusal adds a topic that has a name but no line, and whose record connects it
//!   to the line of the yes;
//! - the original offers that topic beside Goodbye, in that talk and in later ones.

use super::*;

const T_ASKS: u32 = 0xC70;
const T_YES: u32 = 0xC71;
const T_REFUSE: u32 = 0xC72;
const T_COME_BACK: u32 = 0xC73;
const ASKS: u32 = 0xC80;
const YES: u32 = 0xC81;
const REFUSED: u32 = 0xC82;

fn line(id: u32, text: &'static str) -> L {
    L { id, quest: QA, speaker: Some(NPC1), responses: vec![(1, text, 0)], ..L::default() }
}

fn fixture_10550() -> Fixture {
    let asks = topic(T_ASKS, "RecruitAsks", "May I come?", topic_type::TOPIC, 0, 50.0, vec![L { choices: vec![T_YES, T_REFUSE], ..line(ASKS, "May I?") }]);
    let go = topic(T_YES, "RecruitYes", "Count me in.", topic_type::TOPIC, 0, 50.0, vec![L { flags: info_flag::SAY_ONCE, ..line(YES, "Off we go.") }]);
    let refuse = topic(T_REFUSE, "RecruitRefuse", "Not today.", topic_type::TOPIC, 0, 50.0, vec![L { add: vec![T_COME_BACK], end: Some("5"), ..line(REFUSED, "Suit yourself.") }]);
    let back = topic_sharing(T_COME_BACK, "RecruitComeBack", "About that offer.", topic_type::TOPIC, 0, 50.0, &[(QA, YES, 0)], vec![]);
    fixture_bytes(&[plugin_bytes(), top(b"DIAL", &[asks, go, refuse, back].concat())].concat())
}

/// After the refusal the topic that has no line of its own is offered with the topic list,
/// in that talk and in the next one, and choosing it says the line it shares
/// [observed: capture `p212_veronica_asked_later_10550`, 2026-12-29; `GameData::lines_tried`].
#[test]
fn a_topic_with_no_line_of_its_own_is_offered_by_the_line_it_shares() {
    let f = fixture_10550();
    assert!(f.data.lines_by_priority(FormId(T_COME_BACK)).is_empty(), "no line of its own");
    assert_eq!(f.data.lines_tried(FormId(T_COME_BACK)), vec![FormId(YES)]);
    let mut g = game(&f);
    assert_eq!(g.start_dialogue(actor(), Some(FormId(T_ASKS))), Ok(FormId(ASKS)));
    listen(&mut g);
    assert_eq!(pick(&mut g, T_REFUSE), FormId(REFUSED));
    listen(&mut g);
    assert!(offered(&g).contains(&T_COME_BACK), "in that talk: {:X?}", offered(&g));
    assert!(g.dialogue_choices().iter().any(|c| c.goodbye), "beside a Goodbye: {:X?}", offered(&g));
    assert!(g.end_dialogue());
    // A later talk opens with the greeting that leads to the topic list (`at_topic_list`).
    g.said.insert((actor(), FormId(A_FIRST)));
    assert_eq!(g.start_dialogue(actor(), None), Ok(FormId(A_LATER)));
    listen(&mut g);
    assert!(offered(&g).contains(&T_COME_BACK), "in a later talk: {:X?}", offered(&g));
    assert_eq!(pick(&mut g, T_COME_BACK), FormId(YES), "says the line it shares");
}

/// The player's talk ends while the answer the player chose is still being said (the
/// walkthrough's end_talk, a script's ForceFlee, a seamless door left behind): the line still
/// teaches its Add Topics, so the way back is offered in a later talk; its end script does not
/// run, as before [design, #10550; observer check p213]. A line the player did not choose
/// (a follow-up, the greeting) teaches nothing when cut.
#[test]
fn a_chosen_line_cut_by_the_talks_end_still_teaches_its_topics() {
    let f = fixture_10550();
    let mut g = game(&f);
    assert_eq!(g.start_dialogue(actor(), Some(FormId(T_ASKS))), Ok(FormId(ASKS)));
    listen(&mut g);
    assert_eq!(pick(&mut g, T_REFUSE), FormId(REFUSED));
    assert!(g.dialogue.as_ref().is_some_and(|c| c.line.is_some()), "the answer is being said");
    assert!(g.end_dialogue(), "cut off");
    assert!(g.player.topics.contains(&FormId(T_COME_BACK)), "learned all the same");
    assert_eq!(out(&g), 0.0, "its end script did not run");
    g.said.insert((actor(), FormId(A_FIRST)));
    assert_eq!(g.start_dialogue(actor(), None), Ok(FormId(A_LATER)));
    listen(&mut g);
    assert!(offered(&g).contains(&T_COME_BACK), "in a later talk: {:X?}", offered(&g));

    // The same line said as the conversation's first, not chosen, and cut: nothing learned.
    let mut h = game(&f);
    assert_eq!(h.start_dialogue(actor(), Some(FormId(T_REFUSE))), Ok(FormId(REFUSED)));
    assert!(h.end_dialogue());
    assert!(!h.player.topics.contains(&FormId(T_COME_BACK)), "not chosen: not learned");
}
