//! The system-wide route through AudioCurve's sink, against the session's PipeWire. Run with
//! `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_route -- --test-threads=1`.
#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audiocurve_app::engine::Engine;
use audiocurve_app::platform::events::EventQueue;
use audiocurve_app::platform::linux::audio::{LinuxAudio, OUR_SINK};
use audiocurve_app::platform::linux::journal::{Journal, NO_DEFAULT};
use audiocurve_app::platform::linux::pw::{Cmd, Graph, Pw};
use audiocurve_app::platform::{Audio, PlatformEvent};

fn hw() -> bool {
    std::env::var("AUDIOCURVE_HW_TESTS").as_deref() == Ok("1")
}

fn wait_for(what: &str, secs: f64, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(
            start.elapsed() < Duration::from_secs_f64(secs),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Puts the user's configured default back (or its absence) however the test ends.
struct Restore(Option<String>);
impl Drop for Restore {
    fn drop(&mut self) {
        set_chosen(self.0.as_deref());
    }
}

/// Sets `default.configured.audio.sink`, or removes it.
fn set_chosen(sink: Option<&str>) {
    let key = "default.configured.audio.sink";
    let _ = match sink {
        Some(s) => Command::new("pw-metadata")
            .args([
                "0",
                key,
                &format!("{{\"name\":\"{s}\"}}"),
                "Spa:String:JSON",
            ])
            .output(),
        None => Command::new("pw-metadata").args(["-d", "0", key]).output(),
    };
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Setup {
    audio: LinuxAudio,
    pw: Arc<Pw>,
    events: EventQueue,
    journal: Journal,
    dir: tempfile::TempDir,
    /// The device sink the desktop plays to at the start.
    device: String,
    /// The user's configured default at the start, if they ever chose one.
    chosen: Option<String>,
    _restore: Restore,
}

impl Setup {
    /// What the journal holds for `chosen`.
    fn journaled(&self) -> String {
        self.chosen
            .clone()
            .unwrap_or_else(|| NO_DEFAULT.to_string())
    }
}

fn configured(pw: &Pw) -> Option<String> {
    pw.graph().configured_sink
}

fn has_node(g: &Graph, name: &str) -> bool {
    g.sinks.iter().any(|s| s.name == name) || g.streams_running.iter().any(|s| s.node_name == name)
}

fn setup() -> Setup {
    let events = EventQueue::new(Arc::new(|| {}));
    let pw = Arc::new(Pw::start(events.clone()).expect("pipewire"));
    wait_for("the desktop's default", 2.0, || {
        pw.graph().default_sink.is_some()
    });
    let device = pw.graph().default_sink.unwrap();
    let chosen = configured(&pw);
    assert_ne!(
        device, OUR_SINK,
        "a previous run left AudioCurve as the default"
    );
    assert_ne!(
        chosen.as_deref(),
        Some(OUR_SINK),
        "a previous run left AudioCurve chosen"
    );
    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::at(dir.path().to_path_buf());
    let audio = LinuxAudio::with_journal(pw.clone(), events.clone(), journal.clone());
    Setup {
        audio,
        pw,
        events,
        journal,
        dir,
        _restore: Restore(chosen.clone()),
        device,
        chosen,
    }
}

fn engine() -> audiocurve_app::engine::SharedEngine {
    Rc::new(RefCell::new(Arc::new(Engine::new(48_000.0, 4096))))
}

fn current_uid(s: &Setup) -> String {
    s.audio.current_output().expect("a current output").uid
}

#[test]
fn building_a_route_makes_audiocurve_the_default_and_tearing_down_keeps_it() {
    if !hw() {
        return;
    }
    let s = setup();
    let mut builder = s.audio.route_builder(engine());
    let route = builder.build(&current_uid(&s)).expect("route");
    wait_for("audiocurve as the default", 2.0, || {
        configured(&s.pw).as_deref() == Some(OUR_SINK)
    });
    wait_for("audiocurve-out", 2.0, || {
        s.audio.out_target().as_deref() == Some(s.device.as_str())
    });
    // WirePlumber followed: the desktop's streams now play to AudioCurve.
    wait_for("audiocurve as the desktop's default", 2.0, || {
        s.pw.graph().default_sink.as_deref() == Some(OUR_SINK)
    });
    assert_eq!(s.journal.read(), Some(s.journaled()));
    route.tear_down();
    wait_for("audiocurve-out to go", 2.0, || {
        s.audio.out_target().is_none()
    });
    assert_eq!(configured(&s.pw).as_deref(), Some(OUR_SINK));
    assert!(has_node(&s.pw.graph(), OUR_SINK));
}

#[test]
fn releasing_restores_the_users_default_and_clears_the_journal() {
    if !hw() {
        return;
    }
    let s = setup();
    let mut builder = s.audio.route_builder(engine());
    let route = builder.build(&current_uid(&s)).expect("route");
    wait_for("audiocurve as the default", 2.0, || {
        configured(&s.pw).as_deref() == Some(OUR_SINK)
    });
    route.tear_down();
    drop(builder);
    wait_for("the original default", 2.0, || {
        configured(&s.pw) == s.chosen
    });
    // The sink outlives the switch, so the desktop's streams move to the device before it goes:
    // a player whose output vanishes under it may pause (Firefox does).
    wait_for("the desktop's default on the device", 2.0, || {
        s.pw.graph().default_sink.as_deref() == Some(s.device.as_str())
    });
    assert!(
        has_node(&s.pw.graph(), OUR_SINK),
        "the sink went before the streams could move"
    );
    wait_for("the sink to go", 2.0, || !has_node(&s.pw.graph(), OUR_SINK));
    assert_eq!(s.journal.read(), None);
}

#[test]
fn a_stale_default_from_a_killed_run_is_restored_at_start() {
    if !hw() {
        return;
    }
    let s = setup();
    let stale = Kill(
        Command::new("pw-loopback")
            .arg(format!(
                "--capture-props=media.class=Audio/Sink node.name={OUR_SINK}"
            ))
            .spawn()
            .expect("pw-loopback"),
    );
    wait_for("the stale sink", 2.0, || has_node(&s.pw.graph(), OUR_SINK));
    let id =
        s.pw.graph()
            .sinks
            .iter()
            .find(|x| x.name == OUR_SINK)
            .unwrap()
            .id;
    assert!(
        Command::new("wpctl")
            .args(["set-default", &id.to_string()])
            .status()
            .unwrap()
            .success()
    );
    wait_for("audiocurve as the default", 2.0, || {
        configured(&s.pw).as_deref() == Some(OUR_SINK)
    });
    s.journal.write(&s.journaled());
    drop(stale); // kill -9 equivalent: the process is gone without cleaning up.
    wait_for("the stale sink to go", 2.0, || {
        !has_node(&s.pw.graph(), OUR_SINK)
    });
    assert_eq!(
        configured(&s.pw).as_deref(),
        Some(OUR_SINK),
        "WirePlumber should keep the stale value"
    );

    let _fresh = LinuxAudio::with_journal(s.pw.clone(), s.events.clone(), s.journal.clone());
    wait_for("the restored default", 1.0, || {
        configured(&s.pw) == s.chosen
    });
    assert_eq!(s.journal.read(), None);
}

#[test]
fn picking_a_virtual_sink_in_the_desktop_makes_audiocurve_step_aside() {
    if !hw() {
        return;
    }
    let mut s = setup();
    let other = Kill(
        Command::new("pw-loopback")
            .arg("--capture-props=media.class=Audio/Sink node.name=ac-other node.description=Other")
            .spawn()
            .expect("pw-loopback"),
    );
    wait_for("the other sink", 2.0, || {
        has_node(&s.pw.graph(), "ac-other")
    });
    // A sink without a device (a loopback, another app's effects) is not an output: playing into
    // it could loop AudioCurve's own output back into AudioCurve.
    assert!(
        s.audio
            .outputs()
            .iter()
            .all(|o| !o.uid.contains("ac-other"))
    );
    let mut builder = s.audio.route_builder(engine());
    let _route = builder.build(&current_uid(&s)).expect("route");
    wait_for("audiocurve as the default", 2.0, || {
        configured(&s.pw).as_deref() == Some(OUR_SINK)
    });
    s.audio.poll_events();
    let id =
        s.pw.graph()
            .sinks
            .iter()
            .find(|x| x.name == "ac-other")
            .unwrap()
            .id;
    assert!(
        Command::new("wpctl")
            .args(["set-default", &id.to_string()])
            .status()
            .unwrap()
            .success()
    );
    let mut changed = false;
    wait_for("OutputsChanged and no current output", 2.0, || {
        changed |= s
            .audio
            .poll_events()
            .contains(&PlatformEvent::OutputsChanged);
        changed && s.audio.current_output().is_none()
    });
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        configured(&s.pw).as_deref(),
        Some("ac-other"),
        "the user's pick was overridden"
    );
    drop(other);
}

/// The card's active profile index, and a way to set it.
fn card() -> (String, String) {
    let out = Command::new("wpctl").arg("status").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let devices = text.split("Devices:").nth(1).unwrap_or("");
    let id = devices
        .lines()
        .find_map(|l| {
            l.split('.').next().and_then(|n| {
                n.trim_matches(|c: char| !c.is_ascii_digit())
                    .parse::<u32>()
                    .ok()
            })
        })
        .expect("a device")
        .to_string();
    let p = Command::new("pw-cli")
        .args(["e", &id, "Profile"])
        .output()
        .unwrap();
    let p = String::from_utf8_lossy(&p.stdout).to_string();
    let index = p
        .split("Profile:index")
        .nth(1)
        .and_then(|r| r.split("Int ").nth(1))
        .and_then(|r| r.split_whitespace().next())
        .expect("the active profile")
        .to_string();
    (id, index)
}

struct Profile(String, String);
impl Drop for Profile {
    fn drop(&mut self) {
        let _ = Command::new("wpctl")
            .args(["set-profile", &self.0, &self.1])
            .status();
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[test]
fn a_profile_switch_on_the_same_device_keeps_the_output() {
    if !hw() {
        return;
    }
    // Like Bluetooth headphones going from A2DP to HFP: the device stays, its sink is replaced.
    let mut s = setup();
    let (device, index) = card();
    let _back = Profile(device.clone(), index.clone());
    let uid = current_uid(&s);
    let mut builder = s.audio.route_builder(engine());
    let _route = builder.build(&uid).expect("route");
    wait_for("audiocurve-out", 2.0, || s.audio.out_target().is_some());
    let other = if index == "2" { "1" } else { "2" };
    assert!(
        Command::new("wpctl")
            .args(["set-profile", &device, other])
            .status()
            .unwrap()
            .success()
    );
    let mut stalled = false;
    wait_for(
        "the same output again, and a rebuild asked for",
        4.0,
        || {
            let ev = s.audio.poll_events();
            stalled |= ev
                .iter()
                .any(|e| matches!(e, PlatformEvent::RouteStalled { .. }));
            stalled && s.audio.current_output().map(|o| o.uid).as_deref() == Some(uid.as_str())
        },
    );
}

/// The props of the node named `name`, from `pw-dump`.
fn node_props(name: &str) -> Option<serde_json::Value> {
    let out = Command::new("pw-dump").output().ok()?;
    let all: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    all.as_array()?
        .iter()
        .filter_map(|o| o.get("info")?.get("props").cloned())
        .find(|p| p.get("node.name").and_then(|n| n.as_str()) == Some(name))
}

#[test]
fn the_sink_and_the_output_stream_run_on_one_clock() {
    if !hw() {
        return;
    }
    // The two streams are not linked to each other: without a shared group PipeWire may drive
    // them from different devices, whose clocks drift (dropouts and clicks).
    let s = setup();
    let mut builder = s.audio.route_builder(engine());
    let _route = builder.build(&current_uid(&s)).expect("route");
    wait_for("audiocurve-out", 2.0, || s.audio.out_target().is_some());
    std::thread::sleep(Duration::from_millis(300));
    let group =
        |n: &str| node_props(n).and_then(|p| p.get("node.group")?.as_str().map(str::to_owned));
    let (a, b) = (group(OUR_SINK), group("audiocurve-out"));
    assert!(a.is_some(), "the sink has no node.group");
    assert_eq!(a, b);
}

#[test]
fn quitting_twice_over_keeps_the_users_own_default() {
    if !hw() {
        return;
    }
    // Quit releases twice in a row (the builder's drop, then `release_now`). The second must not
    // see the stale "audiocurve" and pick the highest priority output over the user's own: a
    // virtual sink as the user's default is never a fallback, so a wrong pick shows here.
    let s = setup();
    let _other = Kill(
        Command::new("pw-loopback")
            .arg("--capture-props=media.class=Audio/Sink node.name=ac-mine node.description=Mine")
            .spawn()
            .expect("pw-loopback"),
    );
    wait_for("the user's sink", 2.0, || {
        has_node(&s.pw.graph(), "ac-mine")
    });
    Command::new("pw-metadata")
        .args([
            "0",
            "default.configured.audio.sink",
            r#"{"name":"ac-mine"}"#,
            "Spa:String:JSON",
        ])
        .output()
        .unwrap();
    wait_for("the user's default", 2.0, || {
        configured(&s.pw).as_deref() == Some("ac-mine")
    });
    let uid = s
        .audio
        .outputs()
        .first()
        .expect("a real output")
        .uid
        .clone();
    let mut builder = s.audio.route_builder(engine());
    let route = builder.build(&uid).expect("route");
    wait_for("audiocurve as the default", 2.0, || {
        configured(&s.pw).as_deref() == Some(OUR_SINK)
    });
    route.tear_down();
    drop(builder);
    s.pw.release_now(Duration::from_secs(1));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        configured(&s.pw).as_deref(),
        Some("ac-mine"),
        "the user's default was replaced"
    );
}

#[test]
fn with_no_chosen_default_releasing_leaves_none_chosen() {
    if !hw() {
        return;
    }
    // A fresh install has no `default.configured.audio.sink`: AudioCurve must not leave one
    // behind (pinning the desktop to an output the user never picked), but remove its own.
    let mut s = setup();
    set_chosen(None);
    wait_for("no chosen default", 2.0, || configured(&s.pw).is_none());
    s.chosen = None;
    let mut builder = s.audio.route_builder(engine());
    let route = builder.build(&current_uid(&s)).expect("route");
    wait_for("audiocurve as the default", 2.0, || {
        configured(&s.pw).as_deref() == Some(OUR_SINK)
    });
    assert_eq!(s.journal.read().as_deref(), Some(NO_DEFAULT));
    route.tear_down();
    drop(builder);
    wait_for("no chosen default again", 2.0, || {
        configured(&s.pw).is_none()
    });
    wait_for("the desktop's default on the device", 2.0, || {
        s.pw.graph().default_sink.as_deref() == Some(s.device.as_str())
    });
}

/// Waits for `RenderFailed` from `id`.
fn wait_for_failure(s: &Setup, id: uuid::Uuid) {
    wait_for("RenderFailed", 2.0, || {
        s.events
            .drain()
            .iter()
            .any(|e| matches!(e, PlatformEvent::RenderFailed { route_id } if *route_id == id))
    });
}

#[test]
fn two_failed_connects_give_the_default_back() {
    if !hw() {
        return;
    }
    let s = setup();
    let uid = current_uid(&s);
    let mut builder = s.audio.route_builder(engine());
    s.pw.send(Cmd::FailNextConnects(2));
    // What the route controller does: tear down, build once more, then give up.
    for _ in 0..2 {
        let route = builder.build(&uid).expect("route");
        wait_for_failure(&s, route.id());
        route.tear_down();
    }
    wait_for("the user's own default back", 1.0, || {
        configured(&s.pw) == s.chosen
    });
    assert_eq!(s.journal.read(), None);
    wait_for("the desktop's default on the device", 2.0, || {
        s.pw.graph().default_sink.as_deref() == Some(s.device.as_str())
    });
    assert_eq!(current_uid(&s), uid);
}

#[test]
fn a_successful_retry_keeps_our_sink() {
    if !hw() {
        return;
    }
    let s = setup();
    let uid = current_uid(&s);
    let mut builder = s.audio.route_builder(engine());
    s.pw.send(Cmd::FailNextConnects(1));
    let route = builder.build(&uid).expect("route");
    wait_for_failure(&s, route.id());
    // The output is still the one to build for.
    assert_eq!(current_uid(&s), uid);
    route.tear_down();
    let _route = builder.build(&uid).expect("route");
    wait_for("audiocurve as the default", 2.0, || {
        configured(&s.pw).as_deref() == Some(OUR_SINK)
    });
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(configured(&s.pw).as_deref(), Some(OUR_SINK));
    assert_eq!(s.audio.out_target().as_deref(), Some(s.device.as_str()));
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

/// While nothing plays, the sink does not run (apart from a moment when it is new) and reads no
/// new routes: its queue fills up. A route it cannot take fails, and the next one works.
#[test]
fn a_sink_that_stopped_reading_is_replaced() {
    if !hw() {
        return;
    }
    let s = setup();
    let uid = current_uid(&s);
    let mut builder = s.audio.route_builder(engine());
    let first = builder.build(&uid).expect("route");
    wait_for("the sink's volume", 3.0, || {
        s.pw.graph().sink_volume.is_some()
    });
    // It idles within a tick or two of that.
    std::thread::sleep(Duration::from_millis(300));
    first.tear_down();
    let mut failed = false;
    for _ in 0..80 {
        let route = builder.build(&uid).expect("route");
        let (tx, rx) = std::sync::mpsc::channel();
        s.pw.send(Cmd::Flush(tx));
        rx.recv_timeout(Duration::from_secs(2)).expect("a flush");
        let id = route.id();
        failed = s
            .events
            .drain()
            .iter()
            .any(|e| matches!(e, PlatformEvent::RenderFailed { route_id } if *route_id == id));
        route.tear_down();
        if failed {
            break;
        }
    }
    assert!(failed, "80 routes were taken without a sound playing");
    let _route = builder.build(&uid).expect("route");
    wait_for("audiocurve as the desktop's default", 3.0, || {
        s.pw.graph().default_sink.as_deref() == Some(OUR_SINK)
    });
    let file = s.dir.path().join("tone.wav");
    wav(&file, 6.0);
    let _play = Kill(Command::new("pw-play").arg(&file).spawn().expect("pw-play"));
    wait_for("sound through the route", 5.0, || {
        s.events.drain().contains(&PlatformEvent::CaptureWorks)
    });
}

/// Restarts the session's PipeWire and WirePlumber, as a package upgrade or a user
/// troubleshooting sound does.
fn restart_pipewire() {
    let ok = Command::new("systemctl")
        .args(["--user", "restart", "pipewire", "wireplumber"])
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "systemctl --user restart pipewire wireplumber failed");
}

#[test]
fn after_pipewire_restarts_the_route_is_rebuilt_and_the_default_still_given_back() {
    if !hw() {
        return;
    }
    let s = setup();
    let mut builder = s.audio.route_builder(engine());
    let route = builder.build(&current_uid(&s)).expect("route");
    let id = route.id();
    wait_for("audiocurve-out", 2.0, || {
        s.audio.out_target().as_deref() == Some(s.device.as_str())
    });
    s.events.drain();
    restart_pipewire();
    // The connection comes back by itself and asks for the route to be rebuilt.
    let mut seen = Vec::new();
    wait_for("RouteStalled for the route that was live", 15.0, || {
        seen.extend(s.events.drain());
        seen.iter()
            .any(|e| matches!(e, PlatformEvent::RouteStalled { route_id } if *route_id == id))
    });
    wait_for("the device's sink again", 5.0, || {
        s.pw.graph().sinks.iter().any(|x| x.name == s.device)
    });
    // The journal outlived the lost connection: it still holds the user's own default.
    assert_eq!(s.journal.read(), Some(s.journaled()));
    // What the route controller does on `RouteStalled`: tear down and build again.
    route.tear_down();
    let route = builder.build(&current_uid(&s)).expect("rebuilt route");
    wait_for("audiocurve as the default again", 5.0, || {
        configured(&s.pw).as_deref() == Some(OUR_SINK)
    });
    wait_for("audiocurve-out again", 5.0, || {
        s.audio.out_target().as_deref() == Some(s.device.as_str())
    });
    route.tear_down();
    drop(builder);
    wait_for("the user's own default back", 5.0, || {
        configured(&s.pw) == s.chosen
    });
}
