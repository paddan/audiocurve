//! The Linux app's lifecycle, running the built binary in the user's session. Run with
//! `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_lifecycle -- --test-threads=1`.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_audiocurve");

fn hw() -> bool {
    std::env::var("AUDIOCURVE_HW_TESTS").as_deref() == Ok("1")
}

fn configured() -> Option<String> {
    let out = Command::new("pw-metadata")
        .args(["0", "default.configured.audio.sink"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let value = text.split("value:'").nth(1)?.split('\'').next()?;
    let v: serde_json::Value = serde_json::from_str(value).ok()?;
    v.get("name")?.as_str().map(str::to_owned)
}

fn wait_for(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(
            start.elapsed() < Duration::from_secs(secs),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Puts the configured default back and stops the child however the test ends.
struct Guard {
    child: Option<Child>,
    /// The user's configured default at the start, if they ever chose one.
    original: Option<String>,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let key = "default.configured.audio.sink";
        let _ = match &self.original {
            Some(o) => Command::new("pw-metadata")
                .args([
                    "0",
                    key,
                    &format!("{{\"name\":\"{o}\"}}"),
                    "Spa:String:JSON",
                ])
                .output(),
            None => Command::new("pw-metadata").args(["-d", "0", key]).output(),
        };
    }
}

/// Starts the binary in its route test mode; its stderr lines arrive on the channel.
fn start_test_mode() -> (Guard, mpsc::Receiver<String>) {
    start_mode("unmuted")
}

fn start_mode(mode: &str) -> (Guard, mpsc::Receiver<String>) {
    let original = configured();
    assert_ne!(
        original.as_deref(),
        Some("audiocurve"),
        "a previous run left AudioCurve as the default"
    );
    let mut child = Command::new(BIN)
        .env("AUDIOCURVE_TEST_ROUTE_THEN_WAIT", mode)
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary");
    let (tx, rx) = mpsc::channel();
    let stderr = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    (
        Guard {
            child: Some(child),
            original,
        },
        rx,
    )
}

fn signal(child: &Child, sig: &str) {
    assert!(
        Command::new("kill")
            .args([sig, &child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn sigterm_restores_the_default_before_exit() {
    if !hw() {
        return;
    }
    let (mut g, _lines) = start_test_mode();
    wait_for("audiocurve as the default", 5, || {
        configured().as_deref() == Some("audiocurve")
    });
    let child = g.child.as_mut().unwrap();
    signal(child, "-TERM");
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "no exit after SIGTERM"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    g.child = None;
    assert!(status.success(), "{status}");
    assert_eq!(
        configured(),
        g.original.clone(),
        "the default was not restored before exit"
    );
}

#[test]
fn a_second_start_asks_the_first_to_show_and_exits() {
    if !hw() {
        return;
    }
    let (g, lines) = start_test_mode();
    wait_for("audiocurve as the default", 5, || {
        configured().as_deref() == Some("audiocurve")
    });
    let mut second = Command::new(BIN)
        .env_remove("AUDIOCURVE_TEST_ROUTE_THEN_WAIT")
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(s) = second.try_wait().unwrap() {
            break s;
        }
        if start.elapsed() > Duration::from_secs(2) {
            let _ = second.kill();
            panic!("the second start did not exit");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "{status}");
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut asked = false;
    while !asked && Instant::now() < deadline {
        if let Ok(l) = lines.recv_timeout(Duration::from_millis(100)) {
            asked |= l.contains("show-requested");
        }
    }
    assert!(asked, "the first instance was not asked to show");
    let dump = Command::new("pw-dump").output().unwrap();
    let ours = String::from_utf8_lossy(&dump.stdout)
        .matches("\"node.name\": \"audiocurve\"")
        .count();
    assert_eq!(ours, 1, "AudioCurve's sink exists {ours} times");
    drop(g);
}

#[test]
fn one_sigterm_restores_the_default_even_when_the_app_does_not_answer() {
    if !hw() {
        return;
    }
    // A minimized window on Wayland may get no frames, so the app may not see the quit flag;
    // logout sends one SIGTERM, then SIGKILL. The test mode "hang" never looks at the flag.
    let (mut g, _lines) = start_mode("hang");
    wait_for("audiocurve as the default", 5, || {
        configured().as_deref() == Some("audiocurve")
    });
    let child = g.child.as_mut().unwrap();
    signal(child, "-TERM");
    let start = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "no exit after one SIGTERM"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    g.child = None;
    assert_eq!(
        configured(),
        g.original.clone(),
        "the default was not restored"
    );
}
