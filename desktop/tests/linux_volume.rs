//! The device volume through its route, and the desktop's volume keys while AudioCurve's sink
//! is the default. Run with `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_volume --
//! --test-threads=1`.
#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audiocurve_app::engine::Engine;
use audiocurve_app::model::app::{AppModel, Launch};
use audiocurve_app::platform::events::EventQueue;
use audiocurve_app::platform::fake::fake;
use audiocurve_app::platform::linux::audio::{LinuxAudio, OUR_SINK};
use audiocurve_app::platform::linux::journal::Journal;
use audiocurve_app::platform::linux::pw::Pw;
use audiocurve_app::platform::linux::volume::LinuxVolume;
use audiocurve_app::platform::{Audio, Volume};
use audiocurve_core::store::ProfileStore;
use audiocurve_core::volume::VolumeSnapshot;

fn hw() -> bool {
    std::env::var("AUDIOCURVE_HW_TESTS").as_deref() == Ok("1")
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Puts the device's volume and the configured default back however the test ends.
struct Restore {
    volume: LinuxVolume,
    snapshot: VolumeSnapshot,
    muted: bool,
    default: Option<String>,
    sink_id: String,
}
impl Drop for Restore {
    fn drop(&mut self) {
        self.volume.restore(&self.snapshot);
        if !self.muted {
            let _ = Command::new("wpctl")
                .args(["set-mute", &self.sink_id, "0"])
                .status();
        }
        if let Some(d) = &self.default {
            let _ = Command::new("pw-metadata")
                .args([
                    "0",
                    "default.configured.audio.sink",
                    &format!("{{\"name\":\"{d}\"}}"),
                    "Spa:String:JSON",
                ])
                .output();
        }
    }
}

fn start() -> (
    Arc<Pw>,
    LinuxAudio,
    LinuxVolume,
    String,
    Restore,
    tempfile::TempDir,
) {
    let events = EventQueue::new(Arc::new(|| {}));
    let pw = Arc::new(Pw::start(events.clone()).expect("pipewire"));
    let dir = tempfile::tempdir().unwrap();
    let audio = LinuxAudio::with_journal(pw.clone(), events, Journal::at(dir.path().to_path_buf()));
    let volume = LinuxVolume::new(pw.clone());
    let uid = audio.current_output().expect("an output").uid;
    let g = pw.graph();
    let sink = g
        .sinks
        .iter()
        .find(|s| Some(&s.name) == g.default_sink.as_ref())
        .unwrap();
    let restore = Restore {
        volume: LinuxVolume::new(pw.clone()),
        snapshot: volume.snapshot(&uid).expect("a settable output"),
        muted: volume.is_muted(&uid),
        default: g.configured_sink.clone(),
        sink_id: sink.id.to_string(),
    };
    (pw, audio, volume, uid, restore, dir)
}

#[test]
fn snapshot_set_max_and_restore_round_trip() {
    if !hw() {
        return;
    }
    let (_pw, _audio, mut volume, uid, _restore, _dir) = start();
    let s = volume.snapshot(&uid).unwrap();
    assert!(s.scalars.contains_key(&0) && s.scalars.contains_key(&1));
    assert!(volume.set_max(&s));
    let max = volume.snapshot(&uid).unwrap();
    assert!(max.scalars.values().all(|v| *v >= 0.99), "{max:?}");
    volume.restore(&s);
    let back = volume.snapshot(&uid).unwrap();
    for (e, v) in &s.scalars {
        assert!(
            (back.scalars[e] - v).abs() < 0.01,
            "element {e}: {} vs {v}",
            back.scalars[e]
        );
    }
}

#[test]
fn volume_keys_on_audiocurve_reach_the_device_and_the_input_stays_at_unity() {
    if !hw() {
        return;
    }
    let (pw, audio, volume, uid, _restore, _dir) = start();
    let mut builder =
        audio.route_builder(Rc::new(RefCell::new(Arc::new(Engine::new(48_000.0, 4096)))));
    let route = builder.build(&uid).expect("route");
    wait_for("audiocurve as the default", || {
        pw.graph().configured_sink.as_deref() == Some(OUR_SINK)
    });
    wait_for("audiocurve's volume", || pw.graph().sink_volume.is_some());

    assert!(
        Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", "0.3"])
            .status()
            .unwrap()
            .success()
    );
    wait_for("the device at 0.3", || {
        volume
            .snapshot(&uid)
            .is_some_and(|s| (s.scalars[&0] - 0.3).abs() < 0.01)
    });
    wait_for("audiocurve's input at unity", || {
        pw.graph()
            .sink_volume
            .is_some_and(|v| v.soft_volumes.iter().all(|s| (s - 1.0).abs() < 1e-3))
    });
    let shown = pw.graph().sink_volume.unwrap();
    assert!(
        shown.volumes.iter().all(|v| (v - 0.3).abs() < 0.01),
        "the slider shows {shown:?}"
    );

    assert!(
        Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "1"])
            .status()
            .unwrap()
            .success()
    );
    wait_for("the device muted", || volume.is_muted(&uid));
    wait_for("audiocurve's input unmuted", || {
        pw.graph().sink_volume.is_some_and(|v| !v.soft_mute)
    });

    route.tear_down();
    drop(builder);
}

fn wav(path: &std::path::Path, secs: f64) {
    let rate = 48_000u32;
    let frames = (secs * rate as f64) as u32;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + frames * 4).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&[16, 0, 0, 0, 1, 0, 2, 0]);
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&[4, 0, 16, 0]);
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(frames * 4).to_le_bytes());
    for i in 0..frames {
        let v = ((i as f64 * 440.0 * std::f64::consts::TAU / rate as f64).sin() * 8000.0) as i16;
        b.extend_from_slice(&v.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// Nothing plays while the key is pressed, so the sink has no negotiated format yet.
#[test]
fn a_volume_set_in_silence_reaches_the_device_and_stays_when_sound_starts() {
    if !hw() {
        return;
    }
    let (pw, audio, volume, uid, _restore, dir) = start();
    let engine = Arc::new(Engine::new(48_000.0, 4096));
    let mut builder = audio.route_builder(Rc::new(RefCell::new(engine.clone())));
    let route = builder.build(&uid).expect("route");
    wait_for("audiocurve as the default", || {
        pw.graph().default_sink.as_deref() == Some(OUR_SINK)
    });
    wait_for("audiocurve's volume", || pw.graph().sink_volume.is_some());
    let before = volume.snapshot(&uid).unwrap().scalars[&0];
    let level = if before > 0.4 { 0.3 } else { 0.5 };
    let device_at = |v: f32| {
        volume
            .snapshot(&uid)
            .is_some_and(|s| (s.scalars[&0] - v).abs() < 0.01)
    };
    assert!(
        Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &level.to_string()])
            .status()
            .unwrap()
            .success()
    );
    wait_for("the device at the new volume", || device_at(level));

    let file = dir.path().join("tone.wav");
    wav(&file, 3.0);
    let mut play = Command::new("pw-play").arg(&file).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(1000));
    let heard = engine.meters().in_rms_db[0];
    let shown = pw.graph().sink_volume;
    let kept = device_at(level);
    let _ = play.kill();
    let _ = play.wait();
    assert!(kept, "the device's volume moved when the sound started");
    let shown = shown.expect("audiocurve's volume");
    assert!(
        shown.volumes.iter().all(|v| (v - level).abs() < 0.01),
        "the slider shows {shown:?}"
    );
    // The tone is at -15 dB RMS: the sink's own volume does not lower it.
    assert!(heard > -17.0, "the input is attenuated: {heard} dB");
    route.tear_down();
    drop(builder);
}

#[test]
fn a_held_volume_key_reaches_the_device_and_never_attenuates_the_input_for_long() {
    if !hw() {
        return;
    }
    let (pw, audio, volume, uid, _restore, dir) = start();
    let engine = Arc::new(Engine::new(48_000.0, 4096));
    let mut builder = audio.route_builder(Rc::new(RefCell::new(engine.clone())));
    let route = builder.build(&uid).expect("route");
    wait_for("audiocurve as the default", || {
        pw.graph().default_sink.as_deref() == Some(OUR_SINK)
    });
    let file = dir.path().join("tone.wav");
    wav(&file, 4.0);
    let mut play = Command::new("pw-play").arg(&file).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(800));
    let peak = || engine.meters().in_rms_db[0];
    let baseline = peak();
    assert!(
        baseline > -30.0,
        "no tone reaches AudioCurve ({baseline} dB)"
    );
    // Key repeat: a step every 40 ms. The device takes the steps; AudioCurve's input stays at
    // the tone's level, apart from at most a moment per step.
    let steps = [0.5, 0.46, 0.42, 0.38, 0.34, 0.30, 0.26];
    let mut low = 0usize;
    let mut samples = 0usize;
    for v in steps {
        Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &v.to_string()])
            .status()
            .unwrap();
        for _ in 0..4 {
            samples += 1;
            low += usize::from(peak() < baseline - 3.0);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    std::thread::sleep(Duration::from_millis(300));
    let after = peak();
    let _ = play.kill();
    let _ = play.wait();
    let device = volume.snapshot(&uid).unwrap().scalars[&0];
    assert!(
        (device - 0.26).abs() < 0.01,
        "the device reads {device} after the keys"
    );
    assert!(
        (after - baseline).abs() < 1.0,
        "the input stayed attenuated: {after} vs {baseline} dB"
    );
    assert!(
        low * 4 <= samples,
        "the input was attenuated in {low} of {samples} samples"
    );
    route.tear_down();
    drop(builder);
}

#[test]
fn the_hearing_tests_max_volume_is_restored_while_the_route_runs() {
    if !hw() {
        return;
    }
    let (pw, audio, mut volume, uid, _restore, _dir) = start();
    let mut builder =
        audio.route_builder(Rc::new(RefCell::new(Arc::new(Engine::new(48_000.0, 4096)))));
    let route = builder.build(&uid).expect("route");
    wait_for("audiocurve as the default", || {
        pw.graph().configured_sink.as_deref() == Some(OUR_SINK)
    });
    std::thread::sleep(Duration::from_millis(600));
    let before = volume.snapshot(&uid).unwrap();
    assert!(volume.set_max(&before));
    std::thread::sleep(Duration::from_millis(600));
    volume.restore(&before);
    // Long enough for the mirror to have echoed every write both ways.
    std::thread::sleep(Duration::from_millis(1200));
    let after = volume.snapshot(&uid).unwrap();
    assert!(
        (after.scalars[&0] - before.scalars[&0]).abs() < 0.01,
        "{before:?} became {after:?}"
    );
    route.tear_down();
    drop(builder);
}

/// `systemctl --user <verb>` for the session's PipeWire.
fn pipewire_service(verb: &str) {
    let ok = Command::new("systemctl")
        .args(["--user", verb, "pipewire", "wireplumber"])
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "systemctl --user {verb} pipewire wireplumber failed");
}

/// PipeWire is stopped; dropping this starts it again, however the test ends.
struct Outage;
impl Outage {
    fn start() -> Outage {
        pipewire_service("stop");
        Outage
    }
}
impl Drop for Outage {
    fn drop(&mut self) {
        pipewire_service("start");
    }
}

/// Ticks the app in real time until `done`, or panics after `secs`.
fn tick_until(m: &mut AppModel, what: &str, secs: u64, mut done: impl FnMut(&AppModel) -> bool) {
    let start = Instant::now();
    while !done(m) {
        assert!(
            start.elapsed() < Duration::from_secs(secs),
            "timed out waiting for {what}"
        );
        m.tick(Instant::now());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// PipeWire is gone for 15 s while the hearing test's volume is waiting to be restored.
#[test]
fn volume_survives_a_15_second_outage() {
    if !hw() {
        return;
    }
    let (pw, audio, mut volume, uid, _restore, dir) = start();
    let store = ProfileStore::new(dir.path().join("store"));
    let (mut platform, _control) = fake();
    platform.audio = Box::new(audio);
    platform.volume = Box::new(LinuxVolume::new(pw.clone()));
    let launch = Launch {
        from_login_item: false,
    };
    let mut m = AppModel::new(platform, store.clone(), launch, Instant::now());

    let before = volume.snapshot(&uid).unwrap();
    assert!(before.scalars[&0] < 0.9, "nothing to see at {before:?}");
    store.save_pending_volume(before.clone()).unwrap();
    assert!(volume.set_max(&before));
    let outage = Outage::start();
    let down = Instant::now();
    tick_until(&mut m, "the outage to pass", 16, |_| {
        down.elapsed() >= Duration::from_secs(15)
    });
    assert!(!volume.is_ready());
    assert_eq!(store.pending_volumes(), [before.clone()], "untouched");

    drop(outage);
    tick_until(&mut m, "the volume to be restored", 15, |_| {
        store.pending_volumes().is_empty()
    });
    // WirePlumber restores what it saved itself, too: ours must be the one that stays.
    let restored = Instant::now();
    tick_until(&mut m, "things to settle", 4, |_| {
        restored.elapsed() >= Duration::from_secs(3)
    });
    let after = volume.snapshot(&uid).expect("the output is back");
    assert!(
        (after.scalars[&0] - before.scalars[&0]).abs() < 0.01,
        "{before:?} became {after:?}"
    );
    m.quit();
}
