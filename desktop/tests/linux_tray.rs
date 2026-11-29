//! The StatusNotifier tray, against the session bus. Needs a host (KDE, or GNOME with the
//! AppIndicator extension). Run with `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_tray`.
#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audiocurve_app::model::menu::{MenuAction, MenuItem};
use audiocurve_app::platform::Tray;
use audiocurve_app::platform::linux::tray::LinuxTray;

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

/// The id of the item labelled "Quit" in a `GetLayout` reply, as busctl prints it in JSON:
/// each item is `[id, {props}, [children as variants]]`.
fn quit_id(json: &str) -> Option<i64> {
    fn walk(v: &serde_json::Value) -> Option<i64> {
        let item = v.as_array()?;
        let label = item
            .get(1)
            .and_then(|p| p.get("label")?.get("data")?.as_str());
        if label == Some("Quit") {
            return item.first()?.as_i64();
        }
        item.get(2)?
            .as_array()?
            .iter()
            .find_map(|c| walk(c.get("data").unwrap_or(c)))
    }
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    walk(v.get("data")?.get(1)?)
}

#[test]
fn the_tray_is_available_on_a_desktop_with_a_host() {
    if !hw() {
        return;
    }
    let tray = LinuxTray::new(Arc::new(|| {}));
    wait_for("the tray to be available", || tray.is_available());
}

#[test]
fn a_menu_click_comes_back_as_an_action() {
    if !hw() {
        return;
    }
    let mut tray = LinuxTray::new(Arc::new(|| {}));
    tray.set_menu(&[
        MenuItem::Text("Processing".into()),
        MenuItem::Action {
            title: "Quit".into(),
            action: MenuAction::Quit,
        },
    ]);
    std::thread::sleep(Duration::from_millis(300));
    let names = Command::new("busctl")
        .args(["--user", "list", "--no-pager"])
        .output()
        .unwrap();
    let prefix = format!("org.kde.StatusNotifierItem-{}-", std::process::id());
    let name = String::from_utf8_lossy(&names.stdout)
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .find(|n| n.starts_with(&prefix))
        .expect("the tray's bus name")
        .to_string();
    let layout = Command::new("busctl")
        .args([
            "--user",
            "--json=short",
            "--",
            "call",
            &name,
            "/MenuBar",
            "com.canonical.dbusmenu",
            "GetLayout",
            "iias",
            "0",
            "-1",
            "0",
        ])
        .output()
        .unwrap();
    let id = quit_id(&String::from_utf8_lossy(&layout.stdout)).expect("Quit in the menu's layout");
    let ok = Command::new("busctl")
        .args([
            "--user",
            "call",
            &name,
            "/MenuBar",
            "com.canonical.dbusmenu",
            "Event",
            "isvu",
            &id.to_string(),
            "clicked",
            "s",
            "",
            "0",
        ])
        .status()
        .unwrap();
    assert!(ok.success());
    let mut got = Vec::new();
    wait_for("the click", || {
        got.extend(tray.poll_actions());
        !got.is_empty()
    });
    assert_eq!(got, vec![MenuAction::Quit]);
}
