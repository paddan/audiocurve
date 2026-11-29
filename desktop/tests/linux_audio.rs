//! `LinuxAudio`'s outputs against the session's PipeWire. Run with `AUDIOCURVE_HW_TESTS=1`.
#![cfg(target_os = "linux")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use audiocurve_app::platform::Audio;
use audiocurve_app::platform::events::EventQueue;
use audiocurve_app::platform::linux::audio::LinuxAudio;
use audiocurve_app::platform::linux::pw::Pw;

fn hw() -> bool {
    std::env::var("AUDIOCURVE_HW_TESTS").as_deref() == Ok("1")
}

#[test]
fn outputs_list_real_sinks_by_uid_not_node_name() {
    if !hw() {
        return;
    }
    let events = EventQueue::new(Arc::new(|| {}));
    let pw = Arc::new(Pw::start(events.clone()).expect("pipewire"));
    let audio = LinuxAudio::new(pw, events);
    let start = Instant::now();
    while audio.current_output().is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "no current output"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let outputs = audio.outputs();
    assert!(!outputs.is_empty());
    for o in &outputs {
        assert!(!o.uid.contains("alsa_output."), "{} is a node name", o.uid);
    }
    let current = audio.current_output().unwrap();
    assert!(outputs.contains(&current), "{current:?} not in {outputs:?}");
}
