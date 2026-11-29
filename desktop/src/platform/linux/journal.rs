//! The user's configured default sink from before AudioCurve's sink took over, on disk, so a
//! run that ends without cleaning up (SIGKILL, a crash, power loss) is repaired at the next
//! start.

use std::path::{Path, PathBuf};

/// Journaled when the user never chose a default (a fresh install): giving the default back
/// then removes AudioCurve's, rather than pinning an output the user never picked.
pub const NO_DEFAULT: &str = "-";

#[derive(Clone, Debug)]
pub struct Journal {
    path: PathBuf,
}

impl Journal {
    /// A journal in `dir` (the file `dir/default-sink`).
    pub fn at(dir: PathBuf) -> Journal {
        Journal {
            path: dir.join("default-sink"),
        }
    }

    /// `$XDG_STATE_HOME/audiocurve/default-sink`, or `~/.local/state/audiocurve/default-sink`.
    pub fn standard() -> Journal {
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        Journal::at(state.join("audiocurve"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The sink's `node.name`, if one is journaled.
    pub fn read(&self) -> Option<String> {
        let s = std::fs::read_to_string(&self.path).ok()?;
        let s = s.trim();
        (!s.is_empty()).then(|| s.to_owned())
    }

    /// Writes atomically (a temp file renamed over it), so a crash mid-write leaves the old
    /// value or the new one.
    pub fn write(&self, sink: &str) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = self.path.with_extension("tmp");
        if std::fs::write(&tmp, format!("{sink}\n")).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }

    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
