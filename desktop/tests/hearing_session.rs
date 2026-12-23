use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use audiocurve_app::model::app::{AppModel, Launch};
use audiocurve_app::model::hearing::{PauseReason, Phase, StopReason};
use audiocurve_app::platform::PlatformEvent;
use audiocurve_app::platform::fake::{FakeControl, fake};
use audiocurve_core::hearing_test::TestCalibration;
use audiocurve_core::heartbeat::InstanceHeartbeat;
use audiocurve_core::outputs::OutputDevice;
use audiocurve_core::route::RouteTarget;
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

/// Ticks past the route's coalesced apply.
fn settle(m: &mut AppModel, t: &mut Instant) {
    for _ in 0..3 {
        *t += Duration::from_millis(250);
        m.tick(*t);
    }
}

/// Opens the test with a fixed random source: no catch trials, 2.5 s gaps.
fn open(m: &mut AppModel, t: Instant) {
    m.open_hearing_test_with_random(Box::new(|| 0.5), t);
}

fn phase(m: &mut AppModel) -> Phase {
    m.hearing().expect("session open").phase().clone()
}

/// A fake listener: presses as soon as a tone at or above 35 dB HL starts.
struct Listener {
    seen: usize,
}

impl Listener {
    fn new(c: &FakeControl) -> Self {
        Listener {
            seen: c.tone_log().len(),
        }
    }

    fn react(&mut self, m: &mut AppModel, c: &FakeControl, t: Instant) {
        let log = c.tone_log();
        let new = log[self.seen..].to_vec();
        self.seen = log.len();
        for e in new {
            if played_hl(m, &e).is_some_and(|hl| hl >= 35.0 - 1e-6) {
                m.hearing_respond(t);
            }
        }
    }
}

/// The dB HL of a `play:<ear>:<hz>:<dbfs>` entry; None for anything else or a silent catch trial.
fn played_hl(m: &mut AppModel, entry: &str) -> Option<f64> {
    let rest = entry.strip_prefix("play:")?;
    let mut parts = rest.split(':');
    let _ear = parts.next()?;
    let f: f64 = parts.next()?.parse().ok()?;
    let dbfs: f64 = parts.next()?.parse().ok()?;
    let cal = TestCalibration::nominal(m.hearing()?.transducer());
    Some(cal.hl_from_dbfs(dbfs, f))
}

/// Advances the clock deadline by deadline, with the listener answering, until `done`.
fn drive(
    m: &mut AppModel,
    c: &FakeControl,
    t: &mut Instant,
    l: &mut Listener,
    mut done: impl FnMut(&mut AppModel, &FakeControl) -> bool,
) {
    for _ in 0..100_000 {
        if done(m, c) {
            return;
        }
        let d = m.next_deadline().expect("a deadline while testing");
        *t = d.max(*t);
        m.tick(*t);
        l.react(m, c, *t);
    }
    panic!("did not get there");
}

/// Ticks every 10 ms for `ms`, as a running app would.
fn advance_ms(m: &mut AppModel, t: &mut Instant, ms: u64) {
    for _ in 0..ms / 10 {
        *t += Duration::from_millis(10);
        m.tick(*t);
    }
}

fn is_done(m: &mut AppModel, _c: &FakeControl) -> bool {
    matches!(phase(m), Phase::Done(_))
}

fn played_tones(c: &FakeControl) -> usize {
    c.tone_log()
        .iter()
        .filter(|e| e.starts_with("play:"))
        .count()
}

#[test]
fn full_run_saves_a_profile_assigned_to_the_output() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    assert!(m.hearing().unwrap().can_start());
    m.hearing_start(t);
    assert!(m.testing);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    assert!(!m.testing);
    let Phase::Done(result) = phase(&mut m) else {
        unreachable!()
    };
    assert_eq!(result.left.len(), 11);
    assert_eq!(result.right.len(), 11);
    let at_1k = result
        .left
        .iter()
        .find(|p| p.frequency_hz == 1000.0)
        .unwrap();
    assert_eq!(at_1k.hl, 35.0);

    m.hearing_save("  Quiet room  ", true);
    assert!(m.hearing().is_none(), "saving closes the session");
    let list = s.list();
    assert_eq!(list.len(), 1);
    let saved = s.saved(list[0].id).unwrap();
    assert_eq!(saved.name, "Quiet room");
    let record = saved.measurement.expect("the record is kept");
    assert_eq!(record.output.uid, "airpods");
    assert_eq!(record.left, result.left);
    // The version of this build, which build.rs sets.
    assert_eq!(record.app_version, env!("AUDIOCURVE_VERSION"));
    assert_eq!(
        saved.profile.left,
        result.audiogram(audiocurve_core::profile::Ear::Left)
    );
    assert_eq!(saved.profile.left_trim_db, vec![0.0; 12]);
    assert_eq!(
        m.assignments
            .assignment("airpods")
            .and_then(|a| a.profile_id),
        Some(saved.id)
    );
    assert_eq!(m.editor.source_id, Some(saved.id));
}

#[test]
fn blank_name_saves_under_the_default_name_without_assigning() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    m.hearing_save("   ", false);
    let list = s.list();
    assert_eq!(list.len(), 1);
    assert!(
        list[0].name.starts_with("AirPods Pro – "),
        "{}",
        list[0].name
    );
    assert!(m.assignments.assignment("airpods").is_none());
}

#[test]
fn start_is_refused_when_muted_or_others_playing_or_other_host() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);

    c.set_muted("airpods", true);
    open(&mut m, t);
    assert!(m.hearing().unwrap().muted());
    assert!(!m.hearing().unwrap().can_start());
    m.hearing_start(t);
    assert_eq!(phase(&mut m), Phase::Intro);
    c.set_muted("airpods", false);
    t += Duration::from_secs(1);
    m.tick(t);
    assert!(
        !m.hearing().unwrap().muted(),
        "the 1 s check saw the unmute"
    );

    // Start re-reads the checks: a change since the last one-second check counts.
    c.set_others_playing(true);
    assert!(m.hearing().unwrap().can_start(), "not seen yet");
    m.hearing_start(t);
    assert_eq!(phase(&mut m), Phase::Intro);
    assert!(m.hearing().unwrap().others_playing());
    c.set_others_playing(false);
    t += Duration::from_secs(1);
    m.tick(t);
    assert!(m.hearing().unwrap().can_start(), "the 1 s check cleared it");

    s.write_heartbeat(&InstanceHeartbeat {
        pid: u32::MAX - 1,
        host_bundle_id: "com.example.mixer".into(),
        active: true,
        time: SystemTime::now(),
    });
    settle(&mut m, &mut t);
    settle(&mut m, &mut t);
    settle(&mut m, &mut t);
    assert_eq!(m.other_hosts, ["com.example.mixer"]);
    assert_eq!(
        m.hearing().unwrap().blocking_host(),
        Some("com.example.mixer")
    );
    assert!(!m.hearing().unwrap().can_start());
    m.hearing_start(t);
    assert_eq!(phase(&mut m), Phase::Intro);

    assert!(!m.testing);
    assert!(c.volume_log().is_empty());
    assert!(c.tone_log().is_empty());
}

#[test]
fn volume_is_saved_before_max_and_restored_after_finish() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    let pending_at_max: Rc<RefCell<Vec<Vec<VolumeSnapshot>>>> = Rc::default();
    {
        let s = s.clone();
        let seen = pending_at_max.clone();
        c.on_set_max(move |_| seen.borrow_mut().push(s.pending_volumes()));
    }
    open(&mut m, t);
    m.hearing_start(t);
    let at_max = pending_at_max.borrow().clone();
    assert_eq!(at_max.len(), 1);
    assert_eq!(at_max[0].len(), 1);
    assert_eq!(at_max[0][0].device_uid, "airpods");
    assert_eq!(at_max[0][0].scalars.get(&0), Some(&0.5));
    assert_eq!(m.hearing().unwrap().held_volume_uid(), Some("airpods"));

    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    // The 2 s pending-volume retry ran during the test but left the held device alone.
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    assert!(s.pending_volumes().is_empty());
    assert_eq!(c.tone_log().last().map(String::as_str), Some("stop"));
    assert_eq!(m.hearing().unwrap().held_volume_uid(), None);
}

#[test]
fn route_is_paused_during_the_test_and_rebuilt_after() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    assert_eq!(c.route_log(), ["build:airpods"]);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    // The route is torn down before the first tone plays.
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) > 0);
    assert_eq!(c.route_log(), ["build:airpods", "teardown:airpods"]);
    assert_eq!(
        m.route_state(),
        &RouteTarget::Paused {
            device_uid: "airpods".into()
        }
    );
    drive(&mut m, &c, &mut t, &mut l, is_done);
    assert!(!m.testing);
    settle(&mut m, &mut t);
    assert_eq!(
        c.route_log(),
        ["build:airpods", "teardown:airpods", "build:airpods"]
    );
    assert_eq!(
        m.route_state(),
        &RouteTarget::Running {
            device_uid: "airpods".into()
        }
    );
}

#[test]
fn others_playing_pauses_and_resume_rechecks() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 2);

    c.set_others_playing(true);
    drive(&mut m, &c, &mut t, &mut l, |m, _| {
        matches!(phase(m), Phase::Paused(_))
    });
    assert_eq!(phase(&mut m), Phase::Paused(PauseReason::OtherSound));
    assert_eq!(c.tone_log().last().map(String::as_str), Some("stop"));
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    assert!(s.pending_volumes().is_empty());
    assert!(m.testing, "the route stays paused while the test is paused");
    assert!(!m.hearing().unwrap().can_resume());

    // Resume checks again: still playing, so it stays paused.
    m.hearing_resume(t);
    assert_eq!(phase(&mut m), Phase::Paused(PauseReason::OtherSound));
    assert_eq!(c.volume_log().len(), 2);

    // Resume reads the checks itself; it does not wait for the 1 s check.
    c.set_others_playing(false);
    m.hearing_resume(t);
    assert!(matches!(phase(&mut m), Phase::Running(_)));
    assert_eq!(
        c.volume_log(),
        ["max:airpods", "restore:airpods", "max:airpods"]
    );
    assert_eq!(
        c.tone_log()
            .iter()
            .filter(|e| e.starts_with("start:"))
            .count(),
        2
    );

    // A user pause works the same way, and a press while paused counts for nothing.
    m.hearing_pause(t);
    assert_eq!(phase(&mut m), Phase::Paused(PauseReason::User));
    assert_eq!(
        c.volume_log().last().map(String::as_str),
        Some("restore:airpods")
    );
    assert!(m.hearing().unwrap().can_resume());
    m.hearing_respond(t);
    m.hearing_resume(t);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    assert_eq!(
        c.volume_log().last().map(String::as_str),
        Some("restore:airpods")
    );
}

/// Nobody answers. The output is muted `mute_ms` after the first tone started: the test is paused
/// `paused_ms` after it, and plays the same tone again once unmuted and resumed. The checks come
/// 200, 1200 and 2200 ms after the tone started; the tone ends at 1000 and the window at 2500.
fn mute_after_the_first_tone(mute_ms: u64, paused_ms: u64) {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    t += Duration::from_millis(300);
    m.hearing_start(t);
    let run = |m: &mut AppModel, t: &mut Instant, end: Instant| {
        while let Some(d) = m.next_deadline().filter(|d| *d <= end) {
            *t = d.max(*t);
            m.tick(*t);
        }
        *t = end;
    };
    while played_tones(&c) == 0 {
        t = m.next_deadline().unwrap().max(t);
        m.tick(t);
    }
    let first = c.tone_log().last().unwrap().clone();
    let tone = t;
    run(&mut m, &mut t, tone + Duration::from_millis(mute_ms));
    c.set_muted("airpods", true);
    run(&mut m, &mut t, tone + Duration::from_millis(paused_ms));
    assert_eq!(phase(&mut m), Phase::Paused(PauseReason::Muted));
    assert_stopped_then_restored(&c);
    assert_eq!(played_tones(&c), 1);
    assert!(!m.hearing().unwrap().can_resume());
    m.hearing_resume(t);
    assert_eq!(phase(&mut m), Phase::Paused(PauseReason::Muted));

    c.set_muted("airpods", false);
    m.hearing_resume(t);
    assert!(matches!(phase(&mut m), Phase::Running(_)));
    while played_tones(&c) == 1 {
        t = m.next_deadline().unwrap().max(t);
        m.tick(t);
    }
    assert_eq!(c.tone_log().last(), Some(&first), "the same tone again");
}

#[test]
fn muting_during_a_tone_pauses_and_repeats_it() {
    mute_after_the_first_tone(100, 200);
    mute_after_the_first_tone(300, 1000);
}

#[test]
fn muting_during_the_response_window_is_not_a_missed_tone() {
    mute_after_the_first_tone(1100, 1200);
    // Between the last check and the end of the window.
    mute_after_the_first_tone(2300, 2500);
}

/// Muted between two checks, just before the gap ends.
#[test]
fn no_tone_is_played_to_a_muted_output() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    m.tick(t + Duration::from_millis(2400));
    c.set_muted("airpods", true);
    m.tick(t + Duration::from_millis(2500));
    assert_eq!(phase(&mut m), Phase::Paused(PauseReason::Muted));
    assert_eq!(played_tones(&c), 0);
}

#[test]
fn output_change_stops_the_test_and_restores_volume() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);

    let outs = vec![
        OutputDevice {
            uid: "airpods".into(),
            name: "AirPods Pro".into(),
        },
        OutputDevice {
            uid: "speakers".into(),
            name: "Mac Studio Speakers".into(),
        },
    ];
    c.set_outputs(outs, Some("speakers"));
    c.emit(PlatformEvent::OutputsChanged);
    m.tick(t);
    let h = m.hearing().unwrap();
    assert_eq!(*h.phase(), Phase::Intro);
    assert_eq!(h.stop_reason(), Some(StopReason::OutputChanged));
    assert_eq!(c.tone_log().last().map(String::as_str), Some("stop"));
    assert_eq!(
        c.volume_log().last().map(String::as_str),
        Some("restore:airpods")
    );
    assert!(s.pending_volumes().is_empty());
    assert!(!m.testing);
}

#[test]
fn other_host_stops_the_test() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    s.write_heartbeat(&InstanceHeartbeat {
        pid: u32::MAX - 1,
        host_bundle_id: "com.example.mixer".into(),
        active: true,
        time: SystemTime::now(),
    });
    drive(&mut m, &c, &mut t, &mut l, |m, _| phase(m) == Phase::Intro);
    assert_eq!(
        m.hearing().unwrap().stop_reason(),
        Some(StopReason::OtherHost)
    );
    assert_eq!(
        c.volume_log().last().map(String::as_str),
        Some("restore:airpods")
    );
}

#[test]
fn cancel_restores_volume_and_closes() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    m.hearing_cancel(t);
    assert!(m.hearing().is_none());
    assert!(!m.testing);
    assert_eq!(c.tone_log().last().map(String::as_str), Some("stop"));
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    assert!(s.pending_volumes().is_empty());
    settle(&mut m, &mut t);
    assert_eq!(
        c.route_log().last().map(String::as_str),
        Some("build:airpods")
    );
}

#[test]
fn window_closed_stops_the_test() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    m.hearing_window_closed(t);
    let h = m.hearing().unwrap();
    assert_eq!(*h.phase(), Phase::Intro);
    assert_eq!(h.stop_reason(), Some(StopReason::WindowClosed));
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
}

#[test]
fn quit_stops_the_test_and_restores_volume() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    m.quit();
    assert_eq!(c.tone_log().last().map(String::as_str), Some("stop"));
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    assert!(s.pending_volumes().is_empty());
}

#[test]
fn failed_restore_keeps_the_pending_snapshot() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    c.fail_next_restores(1);
    m.hearing_cancel(t);
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    let pending = s.pending_volumes();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].device_uid, "airpods");
    assert_eq!(pending[0].scalars.get(&0), Some(&0.5));
    assert_eq!(pending[0].failed_attempts, 1);
}

#[test]
fn snapshot_left_by_a_failed_restore_is_retried_every_2_s() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    c.fail_next_restores(2);
    m.hearing_cancel(t);
    assert_eq!(s.pending_volumes().len(), 1);
    // The next retry fails too; the one after succeeds.
    let end = t + Duration::from_secs(5);
    while t < end {
        t = m.next_deadline().unwrap().max(t);
        m.tick(t);
    }
    assert_eq!(
        c.volume_log(),
        [
            "max:airpods",
            "restore:airpods",
            "restore:airpods",
            "restore:airpods"
        ]
    );
    assert!(s.pending_volumes().is_empty());
}

/// Ticks deadline by deadline for `secs`.
fn run_for(m: &mut AppModel, t: &mut Instant, secs: u64) {
    let end = *t + Duration::from_secs(secs);
    while let Some(d) = m.next_deadline().filter(|d| *d <= end) {
        *t = d.max(*t);
        m.tick(*t);
    }
    *t = end;
}

/// PipeWire goes away while the volume is raised, and the test ends meanwhile.
#[test]
fn an_outage_does_not_use_up_restore_attempts() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    c.set_volume_ready(false);
    m.hearing_cancel(t);
    run_for(&mut m, &mut t, 16);
    let pending = s.pending_volumes();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].scalars.get(&0), Some(&0.5));
    assert_eq!(pending[0].failed_attempts, 0);
    assert_eq!(c.volume_log(), ["max:airpods"], "nothing to write to");

    c.set_volume_ready(true);
    run_for(&mut m, &mut t, 2);
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    assert_eq!(c.volume(), [(0, Some(0.5))]);
    assert!(s.pending_volumes().is_empty());
}

#[test]
fn a_pending_snapshot_is_adopted_not_replaced_when_raising_again() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    c.fail_next_restores(1);
    m.hearing_pause(t);
    assert_eq!(s.pending_volumes().len(), 1);
    // The pause's restore failed; resume adopts the saved original instead of re-reading.
    m.hearing_resume(t);
    assert_eq!(m.hearing().unwrap().held_volume_uid(), Some("airpods"));
    assert_eq!(s.pending_volumes()[0].failed_attempts, 1);
    m.hearing_cancel(t);
    assert!(s.pending_volumes().is_empty());
}

/// A saved "Kitchen" version loaded and then edited without saving.
fn dirty_kitchen(
    m: &mut AppModel,
    s: &ProfileStore,
    t: Instant,
) -> (uuid::Uuid, audiocurve_core::profile::HearingProfile) {
    let base = audiocurve_core::profile::HearingProfile::flat();
    let kitchen = s.save_new("Kitchen", &base).unwrap().id;
    m.load_profile(kitchen, t);
    let mut edited = base.clone();
    edited.left_trim_db[3] = 4.0;
    m.editor.set_profile(edited.clone(), t);
    assert!(m.editor.is_dirty());
    (kitchen, edited)
}

#[test]
fn saving_with_use_on_saves_unsaved_edits_and_loads_the_result() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    let (kitchen, edited) = dirty_kitchen(&mut m, &s, t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    m.hearing_save("Quiet room", true);
    assert_eq!(
        s.saved(kitchen).unwrap().profile,
        edited,
        "the edits were saved into their version first"
    );
    let new = s
        .list()
        .into_iter()
        .find(|p| p.name == "Quiet room")
        .unwrap();
    assert_eq!(m.editor.source_id, Some(new.id));
    assert_eq!(m.editor.profile, Some(new.profile));
}

#[test]
fn a_measured_profile_can_be_assigned_again() {
    let (d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    let blocked = d.path().join("assignments.json");
    std::fs::create_dir(&blocked).unwrap();
    m.hearing_save("Quiet room", true);
    assert_eq!(phase(&mut m), Phase::AssignFailed);
    assert_eq!(s.list().len(), 1, "the profile itself is saved");
    m.hearing_save("Quiet room", true);
    assert_eq!(phase(&mut m), Phase::AssignFailed);

    std::fs::remove_dir(&blocked).unwrap();
    m.hearing_save("Quiet room", true);
    assert!(m.hearing().is_none());
    let list = s.list();
    assert_eq!(list.len(), 1, "saved once");
    assert_eq!(list[0].name, "Quiet room");
    let on_disk = s.load_assignments();
    assert_eq!(
        on_disk.assignment("airpods").and_then(|a| a.profile_id),
        Some(list[0].id)
    );
    assert_eq!(m.editor.source_id, Some(list[0].id));
}

#[test]
fn saving_without_use_on_keeps_the_loaded_profile_and_its_edits() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    let (kitchen, edited) = dirty_kitchen(&mut m, &s, t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    m.hearing_save("Quiet room", false);
    assert!(s.list().iter().any(|p| p.name == "Quiet room"));
    assert!(
        m.editor.saved.iter().any(|p| p.name == "Quiet room"),
        "the saved list is refreshed"
    );
    assert_eq!(m.editor.source_id, Some(kitchen));
    assert_eq!(m.editor.profile, Some(edited));
}

#[test]
fn saving_with_use_on_for_another_output_keeps_the_loaded_profile() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    dirty_kitchen(&mut m, &s, t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    // The output changed after the test finished: the result belongs to the AirPods.
    let outs = vec![
        OutputDevice {
            uid: "airpods".into(),
            name: "AirPods Pro".into(),
        },
        OutputDevice {
            uid: "speakers".into(),
            name: "Mac Studio Speakers".into(),
        },
    ];
    c.set_outputs(outs, Some("speakers"));
    c.emit(PlatformEvent::OutputsChanged);
    m.tick(t);
    let before = (m.editor.source_id, m.editor.profile.clone());
    m.hearing_save("Quiet room", true);
    let new = s
        .list()
        .into_iter()
        .find(|p| p.name == "Quiet room")
        .unwrap();
    assert_eq!(
        m.assignments
            .assignment("airpods")
            .and_then(|a| a.profile_id),
        Some(new.id)
    );
    assert_eq!((m.editor.source_id, m.editor.profile.clone()), before);
}

// MARK: Safety paths the default fake does not reach

/// The index of the last entry equal to `e` in the ordered tone and volume log.
fn last(c: &FakeControl, e: &str) -> usize {
    c.event_log()
        .iter()
        .rposition(|x| x == e)
        .unwrap_or_else(|| panic!("no {e} in {:?}", c.event_log()))
}

/// Tones went off before the volume came back, and nothing was raised after.
fn assert_stopped_then_restored(c: &FakeControl) {
    let log = c.event_log();
    let (stop, restore) = (last(c, "tone:stop"), last(c, "volume:restore:airpods"));
    assert!(stop < restore, "{log:?}");
    assert!(
        !log[stop..].iter().any(|e| e.starts_with("tone:play")
            || e.starts_with("tone:start")
            || e.starts_with("volume:max")),
        "{log:?}"
    );
}

#[test]
fn volume_not_set_restores_and_stops() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.fail_set_max(true);
    open(&mut m, t);
    m.hearing_start(t);
    let h = m.hearing().unwrap();
    assert_eq!(*h.phase(), Phase::Intro);
    assert_eq!(h.stop_reason(), Some(StopReason::VolumeNotSet));
    assert_eq!(h.held_volume_uid(), None);
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    assert!(last(&c, "volume:max:airpods") < last(&c, "volume:restore:airpods"));
    assert_eq!(c.tone_log().last().map(String::as_str), Some("stop"));
    assert_eq!(played_tones(&c), 0);
    assert!(s.pending_volumes().is_empty());
    assert!(!m.testing);
    // The route was torn down for the start, and comes back.
    settle(&mut m, &mut t);
    assert_eq!(
        m.route_state(),
        &RouteTarget::Running {
            device_uid: "airpods".into()
        }
    );
    assert_eq!(
        c.route_log().last().map(String::as_str),
        Some("build:airpods")
    );
}

#[test]
fn the_route_is_torn_down_before_the_volume_is_raised() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    assert_eq!(
        c.event_log(),
        [
            "route:build:airpods",
            "route:teardown:airpods",
            "tone:start:airpods",
            "volume:max:airpods"
        ]
    );
}

/// The start was refused after the route was torn down: nothing raised, and the route is back.
fn assert_refused_and_running(m: &mut AppModel, c: &FakeControl, t: &mut Instant, uid: &str) {
    assert_eq!(phase(m), Phase::Intro);
    assert!(c.volume_log().is_empty(), "{:?}", c.volume_log());
    assert!(c.tone_log().is_empty(), "{:?}", c.tone_log());
    assert!(!m.testing);
    settle(m, t);
    let uid = uid.to_owned();
    assert_eq!(m.route_state(), &RouteTarget::Running { device_uid: uid });
}

#[test]
fn sound_that_starts_during_the_teardown_stops_the_start() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    let other = c.clone();
    c.on_tear_down(move || other.set_others_playing(true));
    m.hearing_start(t);
    assert!(m.hearing().unwrap().others_playing());
    assert_refused_and_running(&mut m, &c, &mut t, "airpods");
}

#[test]
fn an_output_switch_during_the_teardown_stops_the_start() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    let other = c.clone();
    c.on_tear_down(move || {
        let speakers = OutputDevice {
            uid: "speakers".into(),
            name: "Mac Studio Speakers".into(),
        };
        other.set_outputs(vec![speakers], Some("speakers"));
    });
    m.hearing_start(t);
    assert_refused_and_running(&mut m, &c, &mut t, "speakers");
}

fn write_peer(s: &ProfileStore, age: Duration) {
    s.write_heartbeat(&InstanceHeartbeat {
        pid: u32::MAX - 1,
        host_bundle_id: "com.example.mixer".into(),
        active: true,
        time: SystemTime::now() - age,
    });
}

#[test]
fn a_peer_that_just_appeared_blocks_the_start() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    write_peer(&s, Duration::ZERO);
    m.hearing_start(t);
    assert_eq!(
        m.hearing().unwrap().blocking_host(),
        Some("com.example.mixer")
    );
    assert_refused_and_running(&mut m, &c, &mut t, "airpods");
    assert_eq!(c.route_log(), ["build:airpods"], "the route was left alone");
}

#[test]
fn a_peer_that_just_appeared_stops_the_test_on_resume() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    m.hearing_pause(t);
    write_peer(&s, Duration::ZERO);
    m.hearing_resume(t);
    let h = m.hearing().unwrap();
    assert_eq!(*h.phase(), Phase::Intro);
    assert_eq!(h.stop_reason(), Some(StopReason::OtherHost));
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    assert!(!m.testing);
}

#[test]
fn a_stale_peer_does_not_block_the_start() {
    let (_d, s) = store();
    let (mut m, _c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    write_peer(
        &s,
        InstanceHeartbeat::STALE_AFTER + Duration::from_millis(500),
    );
    m.hearing_start(t);
    assert!(matches!(phase(&mut m), Phase::Running(_)));
}

/// The system switched the output while the test was paused, and the app has not heard of it.
#[test]
fn resume_on_another_output_stops_the_test() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    m.hearing_pause(t);
    let speakers = OutputDevice {
        uid: "speakers".into(),
        name: "Mac Studio Speakers".into(),
    };
    c.set_outputs(vec![speakers], Some("speakers"));
    m.hearing_resume(t);
    let h = m.hearing().unwrap();
    assert_eq!(*h.phase(), Phase::Intro);
    assert_eq!(h.stop_reason(), Some(StopReason::OutputChanged));
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
}

#[test]
fn a_failed_start_brings_the_route_back() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    c.fail_next_tone_starts(1);
    m.hearing_start(t);
    assert_eq!(
        m.hearing().unwrap().stop_reason(),
        Some(StopReason::GeneratorFailed)
    );
    assert!(!m.testing);
    m.tick(t + Duration::from_millis(500));
    assert_eq!(
        c.route_log(),
        ["build:airpods", "teardown:airpods", "build:airpods"]
    );
}

/// The start was refused with `VolumeNotSet`, and nothing is left on.
fn assert_volume_not_set(m: &mut AppModel, s: &ProfileStore) {
    let h = m.hearing().unwrap();
    assert_eq!(*h.phase(), Phase::Intro);
    assert_eq!(h.stop_reason(), Some(StopReason::VolumeNotSet));
    assert_eq!(h.held_volume_uid(), None);
    assert!(!h.remind_volume_down(), "nobody raised it by hand");
    assert!(s.pending_volumes().is_empty());
    assert!(!m.testing);
}

#[test]
fn a_failed_volume_backup_stops_the_start() {
    let (d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    // A directory where the file should be makes the save fail.
    std::fs::create_dir(d.path().join("pending-volume.json")).unwrap();
    open(&mut m, t);
    m.hearing_start(t);
    assert_volume_not_set(&mut m, &s);
    assert!(c.volume_log().is_empty(), "{:?}", c.volume_log());
}

#[test]
fn a_volume_that_cannot_be_read_stops_the_start() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.set_volume(&[(0, None)]);
    open(&mut m, t);
    m.hearing_start(t);
    assert_volume_not_set(&mut m, &s);
    assert!(c.volume_log().is_empty(), "{:?}", c.volume_log());
}

/// Channel 2 can be read first after the snapshot was taken.
#[test]
fn only_saved_elements_are_raised() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.set_volume(&[(1, Some(0.3)), (2, None)]);
    let late = c.clone();
    c.on_set_max(move |_| late.set_volume(&[(1, Some(0.3)), (2, Some(0.4))]));
    open(&mut m, t);
    m.hearing_start(t);
    assert_eq!(c.volume(), [(1, Some(0.3)), (2, Some(0.4))]);
    assert_volume_not_set(&mut m, &s);
}

#[test]
fn every_channel_is_raised_and_gets_its_own_volume_back() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.set_volume(&[(1, Some(0.3)), (2, Some(0.4))]);
    open(&mut m, t);
    m.hearing_start(t);
    assert_eq!(c.volume(), [(1, Some(1.0)), (2, Some(1.0))]);
    m.hearing_cancel(t);
    assert_eq!(c.volume(), [(1, Some(0.3)), (2, Some(0.4))]);
}

#[test]
fn tones_stop_before_the_volume_is_restored_on_pause() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    m.hearing_pause(t);
    assert_stopped_then_restored(&c);
}

#[test]
fn tones_stop_before_the_volume_is_restored_on_finish() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, is_done);
    assert_stopped_then_restored(&c);
}

#[test]
fn tones_stop_before_the_volume_is_restored_on_cancel() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    m.hearing_cancel(t);
    assert_stopped_then_restored(&c);
}

#[test]
fn tones_stop_before_the_volume_is_restored_on_output_change() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    let outs = vec![
        OutputDevice {
            uid: "airpods".into(),
            name: "AirPods Pro".into(),
        },
        OutputDevice {
            uid: "speakers".into(),
            name: "Mac Studio Speakers".into(),
        },
    ];
    c.set_outputs(outs, Some("speakers"));
    c.emit(PlatformEvent::OutputsChanged);
    m.tick(t);
    assert_eq!(
        m.hearing().unwrap().stop_reason(),
        Some(StopReason::OutputChanged)
    );
    assert_stopped_then_restored(&c);
}

#[test]
fn generator_that_fails_to_start_stops_the_test_before_raising() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.fail_next_tone_starts(1);
    open(&mut m, t);
    m.hearing_start(t);
    let h = m.hearing().unwrap();
    assert_eq!(*h.phase(), Phase::Intro);
    assert_eq!(h.stop_reason(), Some(StopReason::GeneratorFailed));
    assert!(c.volume_log().is_empty(), "the volume was never raised");
    assert!(s.pending_volumes().is_empty());
    assert!(!m.testing);
}

#[test]
fn generator_that_stops_mid_run_stops_the_test() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    c.stop_generator();
    drive(&mut m, &c, &mut t, &mut l, |m, _| phase(m) == Phase::Intro);
    assert_eq!(
        m.hearing().unwrap().stop_reason(),
        Some(StopReason::GeneratorStopped)
    );
    assert_stopped_then_restored(&c);
    assert!(s.pending_volumes().is_empty());
    assert!(!m.testing);
}

/// A stalled stream or a dropped command: nobody could hear that tone, so it is no answer.
#[test]
fn a_tone_that_never_rendered_is_not_a_miss() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    c.stall_tones(true);
    while played_tones(&c) == 0 {
        advance_ms(&mut m, &mut t, 10); // nobody answers
    }
    advance_ms(&mut m, &mut t, 5000);
    assert_eq!(phase(&mut m), Phase::Intro);
    assert_eq!(
        m.hearing().unwrap().stop_reason(),
        Some(StopReason::GeneratorStopped)
    );
    assert_eq!(played_tones(&c), 1, "no other level was asked for");
    assert_stopped_then_restored(&c);
    assert_eq!(c.volume_log(), ["max:airpods", "restore:airpods"]);
    assert!(s.pending_volumes().is_empty());
}

#[test]
fn a_tone_that_ends_late_gets_its_whole_response_window() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    open(&mut m, t);
    m.hearing_start(t);
    c.stall_tones(true);
    while played_tones(&c) == 0 {
        advance_ms(&mut m, &mut t, 10);
    }
    let Phase::Running(first) = phase(&mut m) else {
        panic!("not running")
    };
    advance_ms(&mut m, &mut t, 1400);
    c.stall_tones(false); // it ended now, 0.4 s late
    advance_ms(&mut m, &mut t, 1400);
    assert_eq!(phase(&mut m), Phase::Running(first.clone()), "still open");
    m.hearing_respond(t);
    let Phase::Running(next) = phase(&mut m) else {
        panic!("not running")
    };
    assert!(next.level_hl < first.level_hl, "heard: {first:?} {next:?}");
}

#[test]
fn low_sample_rate_refuses_start_and_stops_a_running_test() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.set_sample_rate(22_050.0);
    open(&mut m, t);
    assert!(m.hearing().unwrap().low_sample_rate());
    assert!(!m.hearing().unwrap().can_start());
    m.hearing_start(t);
    assert_eq!(phase(&mut m), Phase::Intro);
    assert!(c.volume_log().is_empty());
    assert!(c.tone_log().is_empty());
    assert!(!m.testing);

    c.set_sample_rate(48_000.0);
    t += Duration::from_secs(1);
    m.tick(t);
    assert!(m.hearing().unwrap().can_start());
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    c.set_sample_rate(22_050.0);
    drive(&mut m, &c, &mut t, &mut l, |m, _| phase(m) == Phase::Intro);
    assert_eq!(
        m.hearing().unwrap().stop_reason(),
        Some(StopReason::LowSampleRate)
    );
    assert_stopped_then_restored(&c);
    assert!(!m.testing);
}

#[test]
fn manual_volume_output_runs_without_raising_and_cancel_returns_to_intro() {
    let (_d, s) = store();
    let (mut m, c, mut t) = start(&s);
    settle(&mut m, &mut t);
    c.set_volume_settable(false);
    open(&mut m, t);
    assert!(!m.hearing().unwrap().volume_settable());
    assert!(m.hearing().unwrap().can_start());
    m.hearing_start(t);
    let mut l = Listener::new(&c);
    drive(&mut m, &c, &mut t, &mut l, |_, c| played_tones(c) >= 1);
    assert!(matches!(phase(&mut m), Phase::Running(_)));
    assert!(c.volume_log().is_empty(), "AudioCurve cannot set it");
    assert!(s.pending_volumes().is_empty());
    assert!(!m.hearing().unwrap().remind_volume_down());

    m.hearing_cancel(t);
    let h = m
        .hearing()
        .expect("cancel goes back to the intro, not closed");
    assert_eq!(*h.phase(), Phase::Intro);
    assert_eq!(h.stop_reason(), None);
    assert!(h.remind_volume_down());
    assert_eq!(c.tone_log().last().map(String::as_str), Some("stop"));
    assert!(!m.testing);
    // On the intro, Cancel closes.
    m.hearing_cancel(t);
    assert!(m.hearing().is_none());
}
