use super::*;

#[test]
fn only_the_latest_complete_override_set_reaches_the_rig() {
    let previous = Arc::new(HashMap::from([("idle.kf".into(), vec!["previous/idle.kf".into()])]));
    let stale = Arc::new(HashMap::from([("idle.kf".into(), vec!["stale/idle.kf".into()])]));
    let newest = Arc::new(HashMap::from([("idle.kf".into(), vec!["new/idle.kf".into()])]));
    let mut view = PlayerOverrides {
        paths: vec!["stale/idle.kf".into()],
        active: previous.clone(),
        pending: Some(stale),
        ..Default::default()
    };
    view.activate_ready(|_| false);
    assert!(Arc::ptr_eq(&view.active, &previous));

    view.paths = vec!["new/idle.kf".into(), "new/walk.kf".into()];
    view.pending = Some(newest.clone());
    view.activate_ready(|path| path.ends_with("idle.kf"));
    assert!(Arc::ptr_eq(&view.active, &previous));
    view.activate_ready(|_| true);
    assert!(Arc::ptr_eq(&view.active, &newest));
    assert!(view.pending.is_none());
}

#[test]
fn a_draw_keeps_its_files_and_a_new_weapon_takes_its_own() {
    let (old, new) = (Some(FormId(1)), Some(FormId(2)));
    let view = PlayerOverrides { taken_weapon: old, ..Default::default() };
    assert!(view.keeps(true, old));
    assert!(!view.keeps(false, old));
    assert!(!view.keeps(true, new));
}

#[test]
fn the_end_of_an_animation_is_told_once() {
    let hold = |t: f32| Some(("m\\aim.kf".to_string(), t));
    let mut c = WeaponClips::default();
    assert_eq!(c.ended(true, 0, None), None);
    assert_eq!(c.ended(true, 0, None), None);
    // The draw is over: once.
    assert_eq!(c.ended(false, 0, hold(0.1)), Some(None));
    assert_eq!(c.ended(false, 0, hold(0.9)), None);
    // The held pose came round, its own file.
    assert_eq!(c.ended(false, 0, hold(1.05)), Some(Some("m\\aim.kf".to_string())));
    assert_eq!(c.ended(false, 0, hold(1.5)), None);
    // A shot.
    assert_eq!(c.ended(false, 1, hold(1.6)), Some(None));
    // Another pose further along is not the old one coming round.
    assert_eq!(c.ended(false, 1, Some(("m\\other.kf".to_string(), 3.0))), None);
}
