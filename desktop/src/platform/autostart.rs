//! Launch at login on Linux: an XDG autostart entry. Pure (paths and contents), so it is tested
//! everywhere.

use std::path::{Path, PathBuf};

/// `$XDG_CONFIG_HOME/autostart/audiocurve.desktop`, or `~/.config/autostart/` without it.
pub fn autostart_path(env: impl Fn(&str) -> Option<String>) -> PathBuf {
    let config = env("XDG_CONFIG_HOME")
        .filter(|c| Path::new(c).is_absolute())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env("HOME").unwrap_or_default()).join(".config"));
    config.join("autostart").join("audiocurve.desktop")
}

/// The entry that starts `exe` hidden (`--login-item`) at login. The path is quoted, with the
/// characters the Desktop Entry spec escapes inside quotes.
pub fn desktop_entry(exe: &Path) -> String {
    let mut quoted = String::new();
    for c in exe.to_string_lossy().chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=AudioCurve\n\
         Comment=Hearing compensation for all sound on the computer\n\
         Exec=\"{quoted}\" --login-item\n\
         Icon=se.lindefors.audiocurve\n\
         Terminal=false\n\
         NoDisplay=true\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}
