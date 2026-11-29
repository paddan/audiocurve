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

#[test]
fn a_network_speaker_is_an_output_and_a_loopback_is_not() {
    if !hw() {
        return;
    }
    // AirPlay (RAOP) and other network sinks have no device but play away from the computer;
    // a loopback or a null sink may play to the default, which is AudioCurve's own sink.
    let events = EventQueue::new(Arc::new(|| {}));
    let pw = Arc::new(Pw::start(events.clone()).expect("pipewire"));
    let Some(net) = pw
        .graph()
        .sinks
        .into_iter()
        .find(|s| s.name.starts_with("raop_sink."))
    else {
        eprintln!("no AirPlay speaker on this network: skipped");
        return;
    };
    let lb = std::process::Command::new("pw-loopback")
        .arg("--capture-props=media.class=Audio/Sink node.name=ac-lb")
        .spawn()
        .unwrap();
    let audio = LinuxAudio::new(pw.clone(), events);
    let start = Instant::now();
    while !pw.graph().sinks.iter().any(|s| s.name == "ac-lb") {
        assert!(start.elapsed() < Duration::from_secs(2), "no loopback");
        std::thread::sleep(Duration::from_millis(20));
    }
    let outputs = audio.outputs();
    let mut lb = lb;
    let _ = lb.kill();
    let _ = lb.wait();
    assert!(
        outputs.iter().any(|o| o.name == net.description),
        "{} missing from {outputs:?}",
        net.description
    );
    assert!(
        outputs.iter().all(|o| !o.uid.contains("ac-lb")),
        "the loopback is offered: {outputs:?}"
    );
}
