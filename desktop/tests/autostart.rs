use audiocurve_app::platform::autostart::*;
use std::path::{Path, PathBuf};

#[test]
fn autostart_lives_under_xdg_config_home_or_dot_config() {
    let env = |k: &str| (k == "XDG_CONFIG_HOME").then(|| "/x/cfg".to_string());
    assert_eq!(
        autostart_path(env),
        PathBuf::from("/x/cfg/autostart/audiocurve.desktop")
    );
    let home = |k: &str| (k == "HOME").then(|| "/home/u".to_string());
    assert_eq!(
        autostart_path(home),
        PathBuf::from("/home/u/.config/autostart/audiocurve.desktop")
    );
}

#[test]
fn the_entry_starts_hidden_with_the_quoted_binary() {
    let e = desktop_entry(Path::new("/opt/Audio Curve/audiocurve"));
    assert!(e.starts_with("[Desktop Entry]\n"));
    assert!(e.contains("\nExec=\"/opt/Audio Curve/audiocurve\" --login-item\n"));
    assert!(e.contains("\nType=Application\n") && e.contains("\nName=AudioCurve\n"));
    assert!(e.contains("\nX-GNOME-Autostart-enabled=true\n") && e.contains("\nNoDisplay=true\n"));
    // The installed icon's name, the app id (packaging/linux/).
    assert!(e.contains("\nIcon=se.lindefors.audiocurve\n"), "{e}");
}
