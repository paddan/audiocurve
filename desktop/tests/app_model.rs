mod support;

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use audiocurve_app::engine::Engine;
use audiocurve_app::i18n::{self, formatted_date_time};
use audiocurve_app::model::app::{AppModel, Launch};
use audiocurve_app::model::levels::Levels;
use audiocurve_app::model::settings::Settings;
use audiocurve_app::model::status::{Tone, status_text};
use audiocurve_app::platform::PlatformEvent;
use audiocurve_app::platform::fake::{FakeControl, fake};
use audiocurve_app::ui::geometry::PlotGeometry;
use audiocurve_core::heartbeat::InstanceHeartbeat;
use audiocurve_core::outputs::{LevelSettings, OutputAssignments, OutputDevice};
use audiocurve_core::profile::{Ear, HearingProfile};
use audiocurve_core::route::{RouteFailure, RouteTarget};
use audiocurve_core::store::ProfileStore;
use support::example_profile;

fn store() -> (tempfile::TempDir, ProfileStore) {
    let dir = tempfile::tempdir().unwrap();
    let s = ProfileStore::new(dir.path().to_path_buf());
    (dir, s)
}

fn start(store: &ProfileStore) -> (AppModel, FakeControl, Instant) {
    let (p, c) = fake();
    let t = Instant::now();
    let m = AppModel::new(
        p,
        store.clone(),
        Launch {
            from_login_item: false,
        },
        t,
    );
    (m, c, t)
}

/// Ticks at each deadline until there is none or 5 s have passed.
fn settle(m: &mut AppModel, t: &mut Instant) {
    let end = *t + Duration::from_secs(5);
    m.tick(*t);
    for _ in 0..1000 {
        match m.next_deadline() {
            Some(d) if d <= end => {
                *t = d.max(*t);
                m.tick(*t);
            }
            _ => break,
        }
    }
}

fn device(uid: &str, name: &str) -> OutputDevice {
    OutputDevice {
        uid: uid.into(),
        name: name.into(),
    }
}

fn airpods() -> OutputDevice {
    device("airpods", "AirPods Pro")
}

fn aids() -> OutputDevice {
    device("aids", "Hearing Aids")
}

fn switch_to(c: &FakeControl, uid: &str) {
    let outs = vec![airpods(), aids(), device("speakers", "Mac Studio Speakers")];
    c.set_outputs(outs, Some(uid));
    c.emit(PlatformEvent::OutputsChanged);
}

fn edited(p: &HearingProfile) -> HearingProfile {
    let mut p = p.clone();
    p.left_trim_db[3] = 4.0;
    p
}

fn running(uid: &str) -> RouteTarget {
    RouteTarget::Running {
        device_uid: uid.into(),
    }
}

#[test]
fn starts_running_on_the_current_output() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    assert_eq!(c.route_log(), ["build:airpods"]);
    assert_eq!(m.route_state(), &running("airpods"));
    assert_eq!(
        status_text(&m),
        ("Active – AirPods Pro".to_string(), Tone::Positive)
    );
    assert!(m.window_open);
    assert!(!m.bypass);
    assert!(m.processing_active());
}

#[test]
fn foreground_mode_starts_bypassed() {
    let (_d, s) = store();
    Settings {
        background_processing: false,
        ..Settings::default()
    }
    .save(s.root());
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    assert!(m.bypass);
    assert!(!m.processing_active());
    assert_eq!(c.route_log(), ["build:airpods"]);

    m.set_bypass(false, t);
    assert!(m.processing_active());
}

#[test]
fn turning_off_tears_down() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    m.set_enabled(false, t);
    settle(&mut m, &mut t);
    assert_eq!(c.route_log(), ["build:airpods", "teardown:airpods"]);
    assert_eq!(m.route_state(), &RouteTarget::Off);
    assert_eq!(status_text(&m), ("Off".to_string(), Tone::Neutral));
    assert!(!m.processing_active());
    assert!(!Settings::load(s.root()).enabled);
}

#[test]
fn unticked_output_pauses_and_says_so() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    m.set_output_enabled(&airpods(), false, t);
    settle(&mut m, &mut t);
    assert_eq!(c.route_log(), ["build:airpods", "teardown:airpods"]);
    assert_eq!(
        m.route_state(),
        &RouteTarget::Paused {
            device_uid: "airpods".into()
        }
    );
    assert_eq!(
        status_text(&m),
        (
            "Paused – AirPods Pro is the output".to_string(),
            Tone::Warning
        )
    );
    assert!(!m.active_outputs.is_checked("airpods"));
    assert_eq!(s.load_active_outputs(), m.active_outputs);
}

#[test]
fn output_change_loads_the_assigned_profile_and_levels() {
    let (_d, s) = store();
    let b = s.save_new("B", &example_profile()).unwrap();
    let levels = LevelSettings {
        strength: 80.0,
        input_gain_db: -3.0,
        output_gain_db: 2.0,
        tone: 10.0,
        mpo_dbfs: -6.0,
        soften_s: 35.0,
    };
    let mut a = OutputAssignments::default();
    a.assign(&aids(), Some(b.id), Some(levels));
    s.save_assignments(&a).unwrap();

    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    assert_eq!(m.editor.source_id, None);

    switch_to(&c, "aids");
    settle(&mut m, &mut t);
    assert_eq!(m.editor.source_id, Some(b.id));
    assert_eq!(m.editor.profile.as_ref(), Some(&b.profile));
    assert_eq!(m.levels.to_settings(), levels);
    assert_eq!(m.current_output, Some(aids()));
    assert_eq!(
        c.route_log(),
        ["build:airpods", "teardown:airpods", "build:aids"]
    );
    assert_eq!(
        status_text(&m),
        ("Active – Hearing Aids".to_string(), Tone::Positive)
    );
}

#[test]
fn output_switch_saves_unsaved_edits_first() {
    let (_d, s) = store();
    let a = s.save_new("A", &example_profile()).unwrap();
    let b = s.save_new("B", &HearingProfile::flat()).unwrap();
    let mut asg = OutputAssignments::default();
    asg.assign(&aids(), Some(b.id), None);
    s.save_assignments(&asg).unwrap();

    let (mut m, c, mut t) = start(&s);
    m.load_profile(a.id, t);
    let changed = edited(&a.profile);
    m.editor.set_profile(changed.clone(), t);
    assert!(m.editor.is_dirty());

    switch_to(&c, "aids");
    settle(&mut m, &mut t);
    assert_eq!(s.saved(a.id).unwrap().profile, changed);
    assert_eq!(m.editor.source_id, Some(b.id));
    assert_eq!(m.editor.profile.as_ref(), Some(&b.profile));
    assert!(!m.editor.is_dirty());
}

/// Makes every save of `file` in the store fail, by putting a directory in its place.
fn block(s: &ProfileStore, file: &str) {
    let _ = std::fs::remove_file(s.root().join(file));
    std::fs::create_dir(s.root().join(file)).unwrap();
}

fn unblock(s: &ProfileStore, file: &str) {
    std::fs::remove_dir(s.root().join(file)).unwrap();
}

#[test]
fn a_failed_assignment_is_reported_and_not_kept() {
    let (_d, s) = store();
    let p = s.save_new("Example", &example_profile()).unwrap();
    let (mut m, _c, _t) = start(&s);
    block(&s, "assignments.json");
    let before = m.assignments.clone();
    m.assign(&aids(), Some(p.id));
    assert_eq!(m.assignments, before);
    assert!(m.editor.error.is_some());

    unblock(&s, "assignments.json");
    m.assign(&aids(), Some(p.id));
    let on_disk = s.load_assignments();
    assert_eq!(on_disk, m.assignments);
    let a = on_disk.assignment("aids").unwrap();
    assert_eq!(a.profile_id, Some(p.id));
    assert_eq!(a.levels, Some(m.levels.to_settings()));
}

#[test]
fn levels_that_cannot_be_saved_are_kept_and_tried_again() {
    let (_d, s) = store();
    let p = s.save_new("Example", &example_profile()).unwrap();
    let (mut m, c, mut t) = start(&s);
    m.assign(&airpods(), Some(p.id));
    block(&s, "assignments.json");
    m.levels.output_gain_db = -7.0;
    advance(&mut m, &mut t, 1000);
    assert!(m.editor.error.is_some());
    // Shown once, though it is tried again.
    m.editor.error = None;
    advance(&mut m, &mut t, 5000);
    assert_eq!(m.editor.error, None);

    // To another output and back: the levels in memory still count.
    switch_to(&c, "aids");
    advance(&mut m, &mut t, 500);
    m.levels.output_gain_db = 0.0;
    switch_to(&c, "airpods");
    advance(&mut m, &mut t, 500);
    assert_eq!(m.levels.output_gain_db, -7.0);

    unblock(&s, "assignments.json");
    advance(&mut m, &mut t, 2500);
    let saved = s.load_assignments().assignment("airpods").unwrap().levels;
    assert_eq!(saved.map(|l| l.output_gain_db), Some(-7.0));
}

/// Unticking an output takes effect also when it cannot be saved: its sound may be too loud.
#[test]
fn active_outputs_that_cannot_be_saved_apply_and_are_tried_again() {
    let (_d, s) = store();
    let (mut m, _c, mut t) = start(&s);
    advance(&mut m, &mut t, 500);
    block(&s, "outputs.json");
    m.set_output_enabled(&airpods(), false, t);
    assert!(m.editor.error.is_some());
    advance(&mut m, &mut t, 500);
    assert!(matches!(m.route_state(), RouteTarget::Paused { .. }));
    unblock(&s, "outputs.json");
    advance(&mut m, &mut t, 2500);
    assert_eq!(s.load_active_outputs(), m.active_outputs);
    assert!(!m.active_outputs.is_checked("airpods"));
}

#[test]
fn levels_on_an_assigned_output_are_saved_after_half_a_second() {
    let (_d, s) = store();
    let p = s.save_new("P", &example_profile()).unwrap();
    let (mut m, _c, mut t) = start(&s);
    settle(&mut m, &mut t);
    m.assign(&airpods(), Some(p.id));
    assert_eq!(
        s.load_assignments()
            .assignment("airpods")
            .unwrap()
            .profile_id,
        Some(p.id)
    );

    m.levels.strength = 75.0;
    m.tick(t);
    m.tick(t + Duration::from_millis(400));
    let saved = |s: &ProfileStore| {
        s.load_assignments()
            .assignment("airpods")
            .unwrap()
            .levels
            .unwrap()
            .strength
    };
    assert_eq!(saved(&s), 50.0);
    m.tick(t + Duration::from_millis(500));
    assert_eq!(saved(&s), 75.0);
    assert_eq!(
        m.assignments
            .assignment("airpods")
            .unwrap()
            .levels
            .unwrap()
            .strength,
        75.0
    );
}

#[test]
fn render_failure_rebuilds_engine_and_route() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    let before = m.engine();
    c.emit(PlatformEvent::RenderFailed {
        route_id: c.running_route_id().unwrap(),
    });
    settle(&mut m, &mut t);
    assert_eq!(
        c.route_log(),
        ["build:airpods", "teardown:airpods", "build:airpods"]
    );
    assert!(!Arc::ptr_eq(&before, &m.engine()));
    assert_eq!(m.route_state(), &running("airpods"));
}

#[test]
fn second_engine_failure_within_10s_latches_and_try_again_recovers() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.emit(PlatformEvent::RenderFailed {
        route_id: c.running_route_id().unwrap(),
    });
    settle(&mut m, &mut t);
    c.emit(PlatformEvent::RenderFailed {
        route_id: c.running_route_id().unwrap(),
    });
    settle(&mut m, &mut t);
    assert_eq!(m.route_state(), &RouteTarget::Failed(RouteFailure::Plugin));
    assert_eq!(
        status_text(&m),
        ("The sound processing stopped".to_string(), Tone::Warning)
    );

    // An output change does not leave the latch.
    switch_to(&c, "aids");
    settle(&mut m, &mut t);
    assert_eq!(m.route_state(), &RouteTarget::Failed(RouteFailure::Plugin));

    let before = m.engine();
    m.retry_engine(t);
    settle(&mut m, &mut t);
    assert_eq!(m.route_state(), &running("aids"));
    assert!(!Arc::ptr_eq(&before, &m.engine()));
}

/// A mid-run IO stall (as around sleep and wake) rebuilds the route but does not count as an
/// engine death: two within 10 s keep processing on, with the same engine.
/// Two engine failures within the window: Failed until the user asks for a new try.
fn latched() -> (tempfile::TempDir, AppModel, FakeControl, Instant) {
    let (d, s) = store();
    let (mut m, c, mut t) = start(&s);
    advance(&mut m, &mut t, 500);
    for _ in 0..2 {
        assert_eq!(m.route_state(), &running("airpods"));
        c.emit(PlatformEvent::RenderFailed {
            route_id: c.running_route_id().unwrap(),
        });
        advance(&mut m, &mut t, 500);
    }
    assert_eq!(m.route_state(), &RouteTarget::Failed(RouteFailure::Plugin));
    (d, m, c, t)
}

#[test]
fn turning_on_retries_a_failed_engine_however_slowly() {
    for off_ms in [0, 100, 201, 5000] {
        let (_d, mut m, _c, mut t) = latched();
        m.set_enabled(false, t);
        advance(&mut m, &mut t, off_ms);
        m.set_enabled(true, t);
        advance(&mut m, &mut t, 500);
        assert_eq!(m.route_state(), &running("airpods"), "off for {off_ms} ms");
    }
}

#[test]
fn a_failed_engine_is_not_retried_by_itself() {
    let (_d, mut m, c, mut t) = latched();
    let built = c.route_log().len();
    advance(&mut m, &mut t, 30_000);
    assert_eq!(m.route_state(), &RouteTarget::Failed(RouteFailure::Plugin));
    assert_eq!(c.route_log().len(), built);
}

#[test]
fn two_route_stalls_within_10s_rebuild_without_latching() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    let before = m.engine();
    let t0 = t;
    for _ in 0..2 {
        c.emit(PlatformEvent::RouteStalled {
            route_id: c.running_route_id().unwrap(),
        });
        settle(&mut m, &mut t);
        assert_eq!(m.route_state(), &running("airpods"));
    }
    assert!(t - t0 < Duration::from_secs(10));
    assert_eq!(
        c.route_log(),
        [
            "build:airpods",
            "teardown:airpods",
            "build:airpods",
            "teardown:airpods",
            "build:airpods"
        ]
    );
    assert!(Arc::ptr_eq(&before, &m.engine()));
}

/// A stall from a route that was already replaced does nothing.
#[test]
fn a_stale_route_stall_is_ignored() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.emit(PlatformEvent::RouteStalled {
        route_id: uuid::Uuid::new_v4(),
    });
    settle(&mut m, &mut t);
    assert_eq!(c.route_log(), ["build:airpods"]);
    assert_eq!(m.route_state(), &running("airpods"));
}

#[test]
fn capture_denied_shows_permission_status_until_turned_off_and_on() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.emit(PlatformEvent::CaptureLooksDenied);
    settle(&mut m, &mut t);
    assert_eq!(
        m.route_state(),
        &RouteTarget::Failed(RouteFailure::Permission)
    );
    assert_eq!(
        status_text(&m),
        (
            "Allow AudioCurve to record system audio".to_string(),
            Tone::Warning
        )
    );
    assert_eq!(c.route_log(), ["build:airpods", "teardown:airpods"]);

    m.set_enabled(false, t);
    settle(&mut m, &mut t);
    assert_eq!(m.route_state(), &RouteTarget::Off);
    m.set_enabled(true, t);
    settle(&mut m, &mut t);
    assert_eq!(m.route_state(), &running("airpods"));
}

/// Swift `checkPermission`: once capture is seen working the permission is granted, and a later
/// silent stretch never latches the permission failure.
#[test]
fn capture_works_grants_the_permission_and_a_later_silence_is_not_denied() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.emit(PlatformEvent::CaptureWorks);
    settle(&mut m, &mut t);
    assert_eq!(m.route_state(), &running("airpods"));
    c.emit(PlatformEvent::CaptureLooksDenied);
    settle(&mut m, &mut t);
    assert_eq!(m.route_state(), &running("airpods"));
    assert_eq!(c.route_log(), ["build:airpods"]);
}

#[test]
fn other_live_hosts_are_reported() {
    let (_d, s) = store();
    let (mut m, _c, mut t) = start(&s);
    settle(&mut m, &mut t);
    assert!(m.other_hosts.is_empty());
    let mine = s.read_heartbeats();
    assert!(mine.iter().any(|b| b.pid == std::process::id()
        && b.host_bundle_id == "se.lindefors.audiocurve"
        && b.active));

    s.write_heartbeat(&InstanceHeartbeat {
        pid: u32::MAX - 1,
        host_bundle_id: "com.example.mixer".into(),
        active: true,
        time: SystemTime::now(),
    });
    settle(&mut m, &mut t);
    assert_eq!(m.other_hosts, ["com.example.mixer"]);
}

#[test]
fn quit_tears_down_first() {
    let (_d, s) = store();
    let p = s.save_new("P", &example_profile()).unwrap();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    m.load_profile(p.id, t);
    m.editor.set_profile(edited(&p.profile), t);
    m.quit();
    assert_eq!(c.route_log(), ["build:airpods", "teardown:airpods"]);
    assert_eq!(m.route_state(), &RouteTarget::Off);
    assert_eq!(s.load_working_copy().unwrap().profile, edited(&p.profile));
    assert!(
        !s.read_heartbeats()
            .iter()
            .any(|b| b.pid == std::process::id())
    );

    m.set_enabled(true, t);
    settle(&mut m, &mut t);
    assert_eq!(c.route_log(), ["build:airpods", "teardown:airpods"]);
}

#[test]
fn hearing_test_status_wins() {
    let (_d, s) = store();
    let (mut m, _c, mut t) = start(&s);
    settle(&mut m, &mut t);
    m.testing = true;
    settle(&mut m, &mut t);
    assert_eq!(
        m.route_state(),
        &RouteTarget::Paused {
            device_uid: "airpods".into()
        }
    );
    assert_eq!(
        status_text(&m),
        ("Hearing test in progress".to_string(), Tone::Neutral)
    );
}

#[test]
fn output_switch_saves_a_never_saved_profile_as_unsaved() {
    let (_d, s) = store();
    let b = s.save_new("B", &HearingProfile::flat()).unwrap();
    let mut asg = OutputAssignments::default();
    asg.assign(&aids(), Some(b.id), None);
    s.save_assignments(&asg).unwrap();

    let (mut m, c, mut t) = start(&s);
    m.editor.set_profile(example_profile(), t);
    let before = SystemTime::now();
    switch_to(&c, "aids");
    settle(&mut m, &mut t);
    let after = SystemTime::now();
    let unsaved: Vec<_> = s
        .list()
        .into_iter()
        .filter(|p| p.name.starts_with("Unsaved – "))
        .collect();
    assert_eq!(unsaved.len(), 1);
    // "Unsaved – <localized date> <HH:MM>".
    let named = |at| format!("Unsaved – {}", formatted_date_time(at, i18n::lang()));
    assert!(
        [named(before), named(after)].contains(&unsaved[0].name),
        "{}",
        unsaved[0].name
    );
    assert_eq!(unsaved[0].profile, example_profile());
    assert_eq!(m.editor.source_id, Some(b.id));
}

#[test]
fn levels_mode_and_toggles_are_kept_between_launches() {
    let (_d, s) = store();
    let (mut m, _c, mut t) = start(&s);
    settle(&mut m, &mut t);
    m.levels.mode = audiocurve_core::fitting::CompressionMode::Speech;
    m.levels.limiter = false;
    m.levels.compression = false;
    m.levels.strength = 80.0;
    m.levels.tone = 30.0;
    m.levels.mpo_dbfs = -7.0;
    m.levels.output_gain_db = -2.0;
    m.levels.input_gain_db = 4.0;
    let changed = m.levels;
    m.quit();

    let (m2, _c2, _t2) = start(&s);
    assert_eq!(m2.levels, changed);
}

#[test]
fn level_changes_are_saved_after_half_a_second() {
    let (_d, s) = store();
    let (mut m, _c, mut t) = start(&s);
    settle(&mut m, &mut t);
    m.levels.limiter = false;
    m.tick(t);
    assert!(m.next_deadline().unwrap() <= t + Duration::from_millis(500));
    m.tick(t + Duration::from_millis(400));
    assert!(audiocurve_app::model::levels::Levels::load(s.root()).limiter);
    m.tick(t + Duration::from_millis(500));
    assert!(!audiocurve_app::model::levels::Levels::load(s.root()).limiter);
}

#[test]
fn an_assigned_outputs_levels_win_over_the_kept_ones() {
    let (_d, s) = store();
    let p = s.save_new("P", &example_profile()).unwrap();
    let assigned = LevelSettings {
        strength: 20.0,
        input_gain_db: -1.0,
        output_gain_db: 1.0,
        tone: 5.0,
        mpo_dbfs: -10.0,
        soften_s: 15.0,
    };
    let mut a = OutputAssignments::default();
    a.assign(&airpods(), Some(p.id), Some(assigned));
    s.save_assignments(&a).unwrap();
    let kept = audiocurve_app::model::levels::Levels {
        strength: 90.0,
        limiter: false,
        mode: audiocurve_core::fitting::CompressionMode::Music,
        ..Default::default()
    };
    kept.save(s.root());

    let (m, _c, _t) = start(&s);
    assert_eq!(m.levels.to_settings(), assigned);
    assert!(
        !m.levels.limiter,
        "what an assignment does not hold is kept"
    );
    assert_eq!(
        m.levels.mode,
        audiocurve_core::fitting::CompressionMode::Music
    );
}

#[test]
fn the_menu_bar_icon_follows_the_route_and_is_pushed_on_change() {
    use audiocurve_app::platform::TrayIconState;
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    assert_eq!(c.tray_icons().last(), Some(&TrayIconState::Active));

    m.set_enabled(false, t);
    settle(&mut m, &mut t);
    assert_eq!(c.tray_icons().last(), Some(&TrayIconState::Problem));
    let icons = c.tray_icons();
    assert!(
        icons.windows(2).all(|w| w[0] != w[1]),
        "pushed only when it changes: {icons:?}"
    );
}

#[test]
fn hiding_the_window_in_background_mode_turns_the_dock_icon_off() {
    let (_d, s) = store();
    let (mut m, c, _t) = start(&s);
    assert_eq!(c.dock_icon(), Some(true));
    m.set_window_open(false);
    assert!(!m.window_open);
    assert_eq!(c.dock_icon(), Some(false));
    m.set_window_open(true);
    assert_eq!(c.dock_icon(), Some(true));
}

#[test]
fn a_login_item_launch_starts_without_the_dock_icon() {
    let (_d, s) = store();
    let (p, c) = fake();
    let m = AppModel::new(
        p,
        s.clone(),
        Launch {
            from_login_item: true,
        },
        Instant::now(),
    );
    assert!(!m.window_open);
    assert_eq!(c.dock_icon(), Some(false));
}

#[test]
fn launch_at_login_is_asked_once_and_only_in_background_mode() {
    let (_d, s) = store();
    let (mut m, _c, _t) = start(&s);
    assert!(m.take_launch_at_login_question());
    assert!(!m.take_launch_at_login_question());
    drop(m);
    // Remembered between launches.
    let (mut m, _c, _t) = start(&s);
    assert!(!m.take_launch_at_login_question());

    let (_d2, s2) = store();
    Settings {
        background_processing: false,
        ..Settings::default()
    }
    .save(s2.root());
    let (mut m, _c, _t) = start(&s2);
    assert!(!m.take_launch_at_login_question());
    // Not marked as asked: turning background mode on later still asks once.
    m.set_background_processing(true);
    assert!(m.take_launch_at_login_question());
}

#[test]
fn no_tray_host_hides_the_tray_but_keeps_the_saved_setting() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    c.set_tray_available(false);
    settle(&mut m, &mut t);
    assert!(!c.tray_visible());
    assert!(!m.tray_shown());
    assert!(!m.tray_available());
    assert!(
        m.settings.show_in_menu_bar,
        "the saved choice is not overwritten"
    );
    c.set_tray_available(true);
    t += Duration::from_millis(250);
    m.tick(t);
    assert!(c.tray_visible());
    assert!(m.tray_shown());
}

#[test]
fn a_tray_host_that_goes_away_hides_the_tray_on_the_next_tick() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    assert!(c.tray_visible());
    c.set_tray_available(false);
    t += Duration::from_millis(250);
    m.tick(t);
    assert!(!c.tray_visible());
}

/// Running on AirPods, with a flat profile and its own ceiling assigned to each of AirPods and
/// the hearing aids.
fn start_with_ceilings(
    store: &ProfileStore,
    airpods_mpo: f64,
    aids_mpo: f64,
) -> (AppModel, FakeControl, Instant) {
    let a = store.save_new("A", &HearingProfile::flat()).unwrap();
    let b = store.save_new("B", &HearingProfile::flat()).unwrap();
    let mut assignments = OutputAssignments::default();
    for (device, id, mpo) in [(airpods(), a.id, airpods_mpo), (aids(), b.id, aids_mpo)] {
        let levels = LevelSettings {
            mpo_dbfs: mpo,
            ..Levels::default().to_settings()
        };
        assignments.assign(&device, Some(id), Some(levels));
    }
    store.save_assignments(&assignments).unwrap();
    let (mut m, c, mut t) = start(store);
    // Start on another output, so AirPods' own profile and levels are loaded.
    switch_to(&c, "speakers");
    settle(&mut m, &mut t);
    switch_to(&c, "airpods");
    settle(&mut m, &mut t);
    assert_eq!(m.route_state(), &running("airpods"));
    assert_eq!(m.levels.mpo_dbfs, airpods_mpo);
    (m, c, t)
}

/// Ticks every 10 ms for `ms`.
fn advance(m: &mut AppModel, t: &mut Instant, ms: u64) {
    for _ in 0..ms / 10 {
        *t += Duration::from_millis(10);
        m.tick(*t);
    }
}

/// Runs `x` through both channels in blocks of 512, as a route's callbacks do. The peak out.
fn play(e: &Engine, x: &[f32]) -> f32 {
    let mut peak = 0f32;
    for block in x.chunks(512) {
        let (mut l, mut r) = (block.to_vec(), block.to_vec());
        // SAFETY: only this thread processes, in blocks under `max_frames`.
        unsafe { e.process(&mut l, &mut r) };
        peak = l.iter().chain(&r).fold(peak, |a, v| a.max(v.abs()));
    }
    peak
}

#[test]
fn the_old_route_keeps_its_params_until_teardown() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start_with_ceilings(&s, -20.0, -1.0);
    let old = m.engine();
    let built = c.route_log().len();
    switch_to(&c, "aids");
    advance(&mut m, &mut t, 10);
    assert_eq!(c.route_log().len(), built, "AirPods' route still runs");
    assert_eq!(m.levels.mpo_dbfs, -1.0, "the aids' levels are loaded");
    assert_eq!(old.last_params().mpo_dbfs, -20.0);
    let tone: Vec<f32> = (0..9600).map(|i| 0.8 * (i as f32 * 0.13).sin()).collect();
    assert!(play(&old, &tone) <= 0.1, "over AirPods' ceiling");
    advance(&mut m, &mut t, 400);
    assert_eq!(c.route_log()[built..], ["teardown:airpods", "build:aids"]);
    assert_eq!(m.engine().last_params().mpo_dbfs, -1.0);
}

#[test]
fn a_new_output_starts_silent() {
    for callbacks_until_teardown in [false, true] {
        let (_d, s) = store();
        let (mut m, c, mut t) = start_with_ceilings(&s, -1.0, -20.0);
        let old = m.engine();
        let mut pulse = [0f32; 512];
        pulse[180] = 0.90;
        play(&old, &pulse);
        switch_to(&c, "aids");
        advance(&mut m, &mut t, 10);
        if callbacks_until_teardown {
            play(&old, &[0.0; 9600]);
        }
        advance(&mut m, &mut t, 400);
        assert_eq!(m.route_state(), &running("aids"));
        assert_eq!(
            play(&m.engine(), &[0.0; 1024]),
            0.0,
            "AirPods' sound came out on the aids (callbacks: {callbacks_until_teardown})"
        );
    }
}

#[test]
fn switching_back_within_the_coalescing_window_keeps_the_engine_live() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start_with_ceilings(&s, -20.0, -1.0);
    switch_to(&c, "aids");
    advance(&mut m, &mut t, 10);
    switch_to(&c, "airpods");
    advance(&mut m, &mut t, 500);
    assert_eq!(m.route_state(), &running("airpods"));
    c.pump(48_000);
    let level = m.engine().meters().in_rms_db[0];
    assert!(level > -60.0, "the route plays another engine: {level} dB");
    assert_eq!(m.engine().last_params().mpo_dbfs, -20.0);
}

/// Drags the left 1 kHz point to 20 dB HL on AirPods, switches to `to` with the button down and
/// drags on to 40. Then back to AirPods, which saves unsaved edits. The thresholds of A and B on
/// disk.
fn drag_across_a_switch(to: Option<&str>) -> (f64, f64) {
    const W: f64 = 640.0;
    const H: f64 = 300.0;
    let (_d, s) = store();
    let (mut m, c, mut t) = start_with_ceilings(&s, -1.0, -1.0);
    let g = PlotGeometry::new(W, H);
    let x = g.x(1000.0);
    m.editor.active_ear = Ear::Left;
    m.editor.begin_drag(x, g.y(0.0), W, H, 0.0..=40.0, t);
    m.editor.drag(x, g.y(20.0), W, H, false, t);
    match to {
        Some(uid) => switch_to(&c, uid),
        None => {
            c.set_outputs(vec![], None);
            c.emit(PlatformEvent::OutputsChanged);
        }
    }
    advance(&mut m, &mut t, 10);
    m.editor.drag(x, g.y(40.0), W, H, false, t);
    m.editor.end_drag();
    advance(&mut m, &mut t, 700);
    switch_to(&c, "airpods");
    advance(&mut m, &mut t, 700);
    m.editor.save();
    let saved = |name: &str| {
        let p = s.list().into_iter().find(|p| p.name == name).unwrap();
        let a = p.profile.audiogram(Ear::Left).clone();
        let q = a.points.iter().find(|q| q.frequency_hz == 1000.0);
        q.unwrap().threshold_db_hl
    };
    (saved("A"), saved("B"))
}

#[test]
fn an_output_switch_during_a_drag_leaves_the_new_profile_alone() {
    assert_eq!(drag_across_a_switch(Some("aids")), (20.0, 0.0));
}

#[test]
fn a_drag_goes_on_when_the_output_disappears() {
    // No other profile is loaded, so the drag still moves the profile it started on.
    assert_eq!(drag_across_a_switch(None), (40.0, 0.0));
}
