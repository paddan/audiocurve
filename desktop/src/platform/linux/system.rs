//! `System` on Linux: launch at login through an XDG autostart entry.

use std::path::PathBuf;

use crate::platform::System;
use crate::platform::autostart::{autostart_path, desktop_entry};

pub struct LinuxSystem;

fn path() -> PathBuf {
    autostart_path(|k| std::env::var(k).ok())
}

/// The binary to start at login: the AppImage itself when running from one (its mounted
/// binary lives in a temporary directory), otherwise this executable.
fn exe() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
}

impl System for LinuxSystem {
    fn launch_at_login(&self) -> bool {
        path().is_file()
    }

    fn set_launch_at_login(&mut self, on: bool) -> Result<(), String> {
        let p = path();
        if !on {
            return match std::fs::remove_file(&p) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let exe = exe().ok_or("the app's own path is unknown")?;
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, desktop_entry(&exe)).map_err(|e| e.to_string())
    }

    /// Linux has no dock icon to hide.
    fn set_dock_icon(&mut self, _shown: bool) {}

    /// PipeWire needs no capture permission.
    fn open_capture_settings(&mut self) {}

    fn app_name(&self, bundle_id: &str) -> String {
        bundle_id.to_string()
    }
}
