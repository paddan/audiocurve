use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use audiocurve_app::model::app::{AppModel, Launch};
use audiocurve_app::model::auto_level::AutoLevelUi;
use audiocurve_app::platform::PlatformEvent;
use audiocurve_app::platform::fake::{FakeControl, fake};
use audiocurve_core::outputs::OutputDevice;
use audiocurve_core::profile::HearingProfile;
use audiocurve_core::store::ProfileStore;
use audiocurve_core::volume::VolumeSnapshot;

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

fn snapshot(uid: &str) -> VolumeSnapshot {
    VolumeSnapshot {
        device_uid: uid.into(),
        scalars: BTreeMap::from([(0, 0.4)]),
        failed_attempts: 0,
    }
}

/// Ticks every 50 ms, pumping 50 ms of audio before each, until the measurement ends.
fn run_measurement(m: &mut AppModel, c: &FakeControl, t: &mut Instant) -> Vec<AutoLevelUi> {
    let mut seen = vec![*m.auto_level()];
    for _ in 0..200 {
        c.pump(2400);
        m.tick(*t);
        if seen.last() != Some(m.auto_level()) {
            seen.push(*m.auto_level());
        }
        if !matches!(m.auto_level(), AutoLevelUi::Measuring { .. }) {
            break;
        }
        *t += Duration::from_millis(50);
    }
    seen
}

#[test]
fn auto_level_measures_60_blocks_then_sets_output_gain() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    m.tick(t); // builds the route
    assert_eq!(*m.auto_level(), AutoLevelUi::Idle);
    m.levels.output_gain_db = 6.0;
    m.start_auto_level(t);
    assert_eq!(*m.auto_level(), AutoLevelUi::Measuring { remaining: 60 });
    assert_eq!(m.next_deadline().map(|d| d <= t), Some(true));
    let seen = run_measurement(&mut m, &c, &mut t);
    assert_eq!(seen.len(), 61, "{seen:?}"); // Measuring 60 down to 1, then Done
    assert_eq!(seen[0], AutoLevelUi::Measuring { remaining: 60 });
    assert_eq!(seen[1], AutoLevelUi::Measuring { remaining: 59 });
    let AutoLevelUi::Done(g) = *seen.last().unwrap() else {
        panic!("{seen:?}")
    };
    assert_ne!(g, 6.0, "the gain was measured, not left as it was");
    assert_eq!(m.levels.output_gain_db, g);
    assert_eq!(g, (g * 10.0).round() / 10.0);
}

#[test]
fn auto_level_with_silence_is_too_quiet() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    c.set_silent(true);
    settle(&mut m, &mut t);
    m.start_auto_level(t);
    run_measurement(&mut m, &c, &mut t);
    assert_eq!(*m.auto_level(), AutoLevelUi::TooQuiet);
    assert_eq!(m.levels.output_gain_db, 0.0);
}

/// Ticks every 50 ms for `ms`, with 50 ms of audio before each when `pump`.
fn run_for(m: &mut AppModel, c: &FakeControl, t: &mut Instant, ms: u64, pump: bool) {
    for _ in 0..ms / 50 {
        if pump {
            c.pump(2400);
        }
        *t += Duration::from_millis(50);
        m.tick(*t);
    }
}

/// Past the route's coalesced apply.
fn settle(m: &mut AppModel, t: &mut Instant) {
    for _ in 0..3 {
        *t += Duration::from_millis(250);
        m.tick(*t);
    }
}

/// A running route that has played for half a second, at an output gain of −20 dB.
fn playing(s: &ProfileStore) -> (AppModel, FakeControl, Instant) {
    let (mut m, c, mut t) = start(s);
    m.levels.output_gain_db = -20.0;
    settle(&mut m, &mut t);
    run_for(&mut m, &c, &mut t, 500, true);
    (m, c, t)
}

#[test]
fn auto_level_needs_a_running_route() {
    let (_d, s) = store();
    let (mut m, c, mut t) = playing(&s);
    m.set_enabled(false, t);
    settle(&mut m, &mut t);
    assert_eq!(c.running_route_id(), None);
    m.start_auto_level(t);
    run_for(&mut m, &c, &mut t, 4000, false);
    assert_eq!(*m.auto_level(), AutoLevelUi::Idle);
    assert_eq!(m.levels.output_gain_db, -20.0);
}

/// Where the audio system stops calling a route nothing plays through.
#[test]
fn auto_level_without_any_sound_says_so() {
    let (_d, s) = store();
    let (mut m, c, mut t) = playing(&s);
    m.start_auto_level(t);
    run_for(&mut m, &c, &mut t, 600, false);
    assert_eq!(*m.auto_level(), AutoLevelUi::TooQuiet);
    assert_eq!(m.levels.output_gain_db, -20.0);
}

#[test]
fn auto_level_counts_a_reading_once() {
    let (_d, s) = store();
    let (mut m, c, mut t) = playing(&s);
    m.start_auto_level(t);
    run_for(&mut m, &c, &mut t, 1000, true);
    let before = *m.auto_level();
    assert!(matches!(before, AutoLevelUi::Measuring { .. }));
    run_for(&mut m, &c, &mut t, 300, false); // a short stall
    assert_eq!(*m.auto_level(), before);
    run_for(&mut m, &c, &mut t, 3000, true);
    assert!(matches!(m.auto_level(), AutoLevelUi::Done(_)));
}

#[test]
fn auto_level_stops_when_the_output_or_settings_change() {
    type Change = fn(&mut AppModel, &FakeControl, Instant);
    let changes: [(&str, Change); 5] = [
        ("output", |_, c, _| {
            let speakers = OutputDevice {
                uid: "speakers".into(),
                name: "Mac Studio Speakers".into(),
            };
            c.set_outputs(vec![speakers], Some("speakers"));
            c.emit(PlatformEvent::OutputsChanged);
        }),
        ("profile", |m, _, t| {
            let mut p = HearingProfile::flat();
            p.left.points[4].threshold_db_hl = 60.0;
            m.editor.set_profile(p, t);
        }),
        ("Input level", |m, _, _| m.levels.input_gain_db = 6.0),
        ("Bypass", |m, _, t| m.set_bypass(true, t)),
        ("engine", |_, c, _| {
            c.emit(PlatformEvent::RenderFailed {
                route_id: c.running_route_id().unwrap(),
            });
        }),
    ];
    for (what, change) in changes {
        let (_d, s) = store();
        let (mut m, c, mut t) = playing(&s);
        m.start_auto_level(t);
        run_for(&mut m, &c, &mut t, 1000, true);
        assert!(
            matches!(m.auto_level(), AutoLevelUi::Measuring { .. }),
            "{what}"
        );
        change(&mut m, &c, t);
        run_for(&mut m, &c, &mut t, 2100, true); // longer than what was left
        assert_eq!(*m.auto_level(), AutoLevelUi::Idle, "{what}");
        assert_eq!(m.levels.output_gain_db, -20.0, "{what}");
    }
}

#[test]
fn pending_volume_is_restored_at_start_and_cleared() {
    let (_d, s) = store();
    s.save_pending_volume(snapshot("airpods")).unwrap();
    let (m, c, _t) = start(&s);
    assert_eq!(c.volume_log(), vec!["restore:airpods".to_string()]);
    assert!(s.pending_volumes().is_empty());
    drop(m);
}

#[test]
fn pending_volume_of_absent_device_waits_until_it_returns() {
    let (_d, s) = store();
    s.save_pending_volume(snapshot("usb")).unwrap();
    let (mut m, c, mut t) = start(&s);
    assert!(c.volume_log().is_empty());
    assert_eq!(s.pending_volumes().len(), 1);
    // Ticking alone does not restore it.
    t += Duration::from_secs(3);
    m.tick(t);
    assert!(c.volume_log().is_empty());
    let outs = vec![
        OutputDevice {
            uid: "airpods".into(),
            name: "AirPods Pro".into(),
        },
        OutputDevice {
            uid: "usb".into(),
            name: "USB".into(),
        },
    ];
    c.set_outputs(outs, Some("airpods"));
    c.emit(PlatformEvent::OutputsChanged);
    m.tick(t);
    assert_eq!(c.volume_log(), vec!["restore:usb".to_string()]);
    assert!(s.pending_volumes().is_empty());
}
