use audiocurve_app::platform::sink_policy::*;

fn s(uid: &str, priority: i64) -> Sink {
    Sink {
        uid: uid.into(),
        priority,
    }
}

#[test]
fn falls_back_to_the_remembered_output_when_it_is_still_there() {
    assert_eq!(
        fallback_output(
            "audiocurve",
            Some("hdmi"),
            &[s("jack", 1000), s("hdmi", 500)]
        ),
        Some("hdmi".into())
    );
}

#[test]
fn falls_back_to_the_highest_priority_when_the_remembered_one_is_gone() {
    assert_eq!(
        fallback_output("audiocurve", Some("bt"), &[s("jack", 1000), s("hdmi", 500)]),
        Some("jack".into())
    );
    assert_eq!(
        fallback_output("audiocurve", None, &[s("b", 7), s("a", 7)]),
        Some("a".into())
    );
}

#[test]
fn no_real_output_left_means_no_fallback() {
    assert_eq!(fallback_output("audiocurve", Some("bt"), &[]), None);
}

#[test]
fn the_default_moving_to_our_sink_is_ignored_even_before_an_output_is_current() {
    assert_eq!(
        on_default_changed("audiocurve", "audiocurve", None),
        DefaultChange::Ignore
    );
}

#[test]
fn picking_the_current_output_reasserts_and_picking_another_switches() {
    assert_eq!(
        on_default_changed("audiocurve", "jack", Some("jack")),
        DefaultChange::Reassert
    );
    assert_eq!(
        on_default_changed("audiocurve", "bt", Some("jack")),
        DefaultChange::SwitchTo("bt".into())
    );
    assert_eq!(
        on_default_changed("audiocurve", "bt", None),
        DefaultChange::SwitchTo("bt".into())
    );
}

#[test]
fn a_stale_default_from_an_unclean_exit_is_restored_from_the_journal() {
    assert_eq!(
        startup_restore(Some("audiocurve"), "audiocurve", Some("jack")),
        Some("jack".into())
    );
    assert_eq!(
        startup_restore(Some("jack"), "audiocurve", Some("hdmi")),
        None
    );
    assert_eq!(
        startup_restore(Some("audiocurve"), "audiocurve", None),
        None
    );
    assert_eq!(
        startup_restore(Some("audiocurve"), "audiocurve", Some("audiocurve")),
        None
    );
}

#[test]
fn our_own_sink_is_never_a_fallback() {
    assert_eq!(
        fallback_output("audiocurve", Some("audiocurve"), &[s("audiocurve", 9999)]),
        None
    );
    assert_eq!(
        fallback_output("audiocurve", None, &[s("audiocurve", 9999), s("jack", 1)]),
        Some("jack".into())
    );
}
