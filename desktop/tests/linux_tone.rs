//! The hearing test's tone and other apps' activity, against the session's PipeWire. Run with
//! `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_tone -- --test-threads=1`.
#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audiocurve_app::engine::Engine;
use audiocurve_app::platform::events::EventQueue;
use audiocurve_app::platform::linux::activity::LinuxActivity;
use audiocurve_app::platform::linux::audio::{LinuxAudio, OUR_SINK};
use audiocurve_app::platform::linux::journal::Journal;
use audiocurve_app::platform::linux::pw::Pw;
use audiocurve_app::platform::linux::tone::LinuxTestTone;
use audiocurve_app::platform::{Activity, Audio, TestTone};
use audiocurve_core::profile::Ear;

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

/// The nodes `node` plays into, from `pw-link -l` ("<node>:<port>" lines, each followed by
/// its links indented with "|->").
fn linked_to(node: &str) -> Vec<String> {
    let out = Command::new("pw-link").arg("-l").output().expect("pw-link");
    let text = String::from_utf8_lossy(&out.stdout);
    let mut current = String::new();
    let mut targets = Vec::new();
    for line in text.lines() {
        if let Some(link) = line.trim_start().strip_prefix("|-> ") {
            if current == node {
                targets.push(link.split(':').next().unwrap_or("").to_string());
            }
        } else if !line.trim_start().starts_with('|') {
            current = line.split(':').next().unwrap_or("").to_string();
        }
    }
    targets
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Puts the configured default back however the test ends.
struct Restore(Option<String>);
impl Drop for Restore {
    fn drop(&mut self) {
        if let Some(d) = &self.0 {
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
        let v = ((i as f64 * 440.0 * std::f64::consts::TAU / rate as f64).sin() * 3000.0) as i16;
        b.extend_from_slice(&v.to_le_bytes());
        b.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

#[test]
fn the_tone_plays_on_the_device_not_through_audiocurve() {
    if !hw() {
        return;
    }
    let events = EventQueue::new(Arc::new(|| {}));
    let pw = Arc::new(Pw::start(events.clone()).expect("pipewire"));
    let _restore = Restore(pw.graph().configured_sink);
    let dir = tempfile::tempdir().unwrap();
    let audio = LinuxAudio::with_journal(pw.clone(), events, Journal::at(dir.path().to_path_buf()));
    let current = audio.current_output().expect("an output");
    let device_sink = pw.graph().default_sink.unwrap();
    let mut builder =
        audio.route_builder(Rc::new(RefCell::new(Arc::new(Engine::new(48_000.0, 4096)))));
    let route = builder.build(&current.uid).expect("route");
    wait_for("audiocurve as the default", || {
        pw.graph().default_sink.as_deref() == Some(OUR_SINK)
    });

    let mut tone = LinuxTestTone::new(pw.clone());
    tone.start(&current.uid).expect("the tone starts");
    assert!(tone.is_playing());
    assert_eq!(tone.sample_rate(&current.uid), 48_000.0);
    tone.play(Ear::Left, 1000.0, Some(-40.0));
    let asked = Instant::now();
    assert!(!tone.is_tone_finished());
    wait_for("the tone linked to the device", || {
        !linked_to("audiocurve-tone").is_empty()
    });
    let targets = linked_to("audiocurve-tone");
    assert!(
        targets.iter().all(|t| *t == device_sink),
        "the tone plays into {targets:?}"
    );
    while !tone.is_tone_finished() {
        assert!(asked.elapsed() < Duration::from_secs(2), "the tone's end");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        asked.elapsed() > Duration::from_millis(900),
        "a whole tone in {:?}",
        asked.elapsed()
    );
    tone.stop();
    assert!(!tone.is_playing());
    assert!(!tone.is_tone_finished());
    wait_for("the tone to go", || linked_to("audiocurve-tone").is_empty());

    route.tear_down();
    drop(builder);
}

/// A silent output that counts as one of the session's, since it says it plays over the network.
struct NullSink(&'static str);
impl NullSink {
    fn new(name: &'static str, position: &str) -> NullSink {
        let props = format!(
            "{{ factory.name=support.null-audio-sink node.name={name} media.class=Audio/Sink \
             node.network=true object.linger=true audio.position=[{position}] }}"
        );
        let made = Command::new("pw-cli")
            .args(["create-node", "adapter", &props])
            .output();
        assert!(made.expect("pw-cli").status.success());
        NullSink(name)
    }
}
impl Drop for NullSink {
    fn drop(&mut self) {
        let _ = Command::new("pw-cli").args(["destroy", self.0]).output();
    }
}

/// Its only channel is the left one, so the right ear's tones would be lost and count as missed.
#[test]
fn a_mono_output_is_refused() {
    if !hw() {
        return;
    }
    let _stereo = NullSink::new("audiocurve-test-stereo", "FL FR");
    let _mono = NullSink::new("audiocurve-test-mono", "MONO");
    let pw = Arc::new(Pw::start(EventQueue::new(Arc::new(|| {}))).expect("pipewire"));
    wait_for("the test's outputs", || {
        let g = pw.graph();
        let has = |name: &str| g.sinks.iter().any(|s| s.name == name);
        has("audiocurve-test-stereo") && has("audiocurve-test-mono")
    });
    let mut tone = LinuxTestTone::new(pw.clone());
    tone.start("net:audiocurve-test-stereo")
        .expect("two channels");
    tone.stop();
    let refused = tone.start("net:audiocurve-test-mono");
    assert!(refused.is_err_and(|e| e.contains("1 channel")));
    assert!(!tone.is_playing());
    wait_for("the tone to go", || linked_to("audiocurve-tone").is_empty());
}

#[test]
fn another_app_playing_is_seen() {
    if !hw() {
        return;
    }
    let events = EventQueue::new(Arc::new(|| {}));
    let pw = Arc::new(Pw::start(events).expect("pipewire"));
    let activity = LinuxActivity::new(pw.clone());
    let uid = {
        let g = pw.graph();
        let sink = g
            .sinks
            .iter()
            .find(|s| Some(&s.name) == g.default_sink.as_ref())
            .unwrap()
            .clone();
        audiocurve_app::platform::linux::audio::output_of(&g, &sink)
            .unwrap()
            .uid
    };
    assert!(
        !activity.others_playing(),
        "something else is playing already"
    );

    let mut tone = LinuxTestTone::new(pw.clone());
    tone.start(&uid).expect("the tone starts");
    tone.play(Ear::Right, 1000.0, Some(-40.0));
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !activity.others_playing(),
        "our own tone counts as another app"
    );
    tone.stop();

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.wav");
    wav(&file, 3.0);
    let _play = Kill(Command::new("pw-play").arg(&file).spawn().expect("pw-play"));
    wait_for("pw-play to be seen", || activity.others_playing());
}
