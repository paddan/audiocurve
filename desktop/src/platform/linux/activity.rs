//! `Activity` on Linux: is another app playing sound right now?

use std::sync::Arc;

use super::pw::Pw;
use crate::platform::Activity;

pub struct LinuxActivity {
    pw: Arc<Pw>,
}

impl LinuxActivity {
    pub fn new(pw: Arc<Pw>) -> LinuxActivity {
        LinuxActivity { pw }
    }
}

impl Activity for LinuxActivity {
    /// A running playback stream that is not one of AudioCurve's own.
    fn others_playing(&self) -> bool {
        self.pw
            .graph()
            .streams_running
            .iter()
            .any(|s| !s.node_name.starts_with("audiocurve"))
    }
}
