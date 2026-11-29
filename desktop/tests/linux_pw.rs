//! The PipeWire thread's graph view, against the session's real PipeWire. Run with
//! `AUDIOCURVE_HW_TESTS=1`; never in CI.
#![cfg(target_os = "linux")]

use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};

use audiocurve_app::platform::PlatformEvent;
use audiocurve_app::platform::events::EventQueue;
use audiocurve_app::platform::linux::pw::{Graph, Pw};

fn hw() -> bool {
    std::env::var("AUDIOCURVE_HW_TESTS").as_deref() == Ok("1")
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn has_sink(g: &Graph, name: &str) -> bool {
    g.sinks.iter().any(|s| s.name == name)
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn sees_the_sinks_devices_and_default() {
    if !hw() {
        return;
    }
    let pw = Pw::start(EventQueue::new(Arc::new(|| {}))).expect("pipewire");
    wait_for("sinks and the default", || {
        let g = pw.graph();
        !g.sinks.is_empty() && g.default_sink.is_some()
    });
    let g = pw.graph();
    let default = g.default_sink.clone().unwrap();
    assert!(
        has_sink(&g, &default),
        "default {default} not among {:?}",
        g.sinks
    );
    for s in g.sinks.iter().filter(|s| s.device_id.is_some()) {
        let d = &g.devices[&s.device_id.unwrap()];
        assert!(
            !d.output_routes.is_empty(),
            "{} has no output route",
            d.name
        );
    }
}

#[test]
fn a_new_sink_sends_outputs_changed() {
    if !hw() {
        return;
    }
    let events = EventQueue::new(Arc::new(|| {}));
    let pw = Pw::start(events.clone()).expect("pipewire");
    wait_for("the first graph", || !pw.graph().sinks.is_empty());
    events.drain();
    let child = Kill(
        Command::new("pw-loopback")
            .arg("--capture-props=media.class=Audio/Sink node.name=ac-test-sink")
            .spawn()
            .expect("pw-loopback"),
    );
    let mut changed = false;
    wait_for("ac-test-sink", || {
        changed |= events.drain().contains(&PlatformEvent::OutputsChanged);
        changed && has_sink(&pw.graph(), "ac-test-sink")
    });
    drop(child);
    wait_for("ac-test-sink to go", || {
        !has_sink(&pw.graph(), "ac-test-sink")
    });
}
