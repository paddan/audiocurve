//! The real platform on Linux: PipeWire for audio, StatusNotifier for the tray, XDG for
//! autostart.

pub mod activity;
pub mod audio;
pub mod icons;
pub mod journal;
pub mod pw;
pub mod route;
pub mod single_instance;
pub mod sink;
pub mod system;
pub mod tone;
pub mod tray;
pub mod volume;

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use super::events::{EventQueue, Waker};
use super::{Platform, Wording};

thread_local! {
    static DATA_THREAD: Cell<bool> = const { Cell::new(false) };
}

/// Marks this thread as PipeWire's data thread (from its process callbacks), whose panics are
/// caught where they happen.
pub(crate) fn mark_data_thread() {
    DATA_THREAD.with(|d| d.set(true));
}

/// This is PipeWire's data thread.
pub fn is_data_thread() -> bool {
    DATA_THREAD.with(Cell::get)
}

/// Assembles the Linux platform, and returns the PipeWire handle so the app can give the
/// user's default output back on every way out. `waker` is called after an event, from any
/// thread. Builds no route and touches no volume; a stale default from a run that did not exit
/// cleanly is repaired first. The tray icon appears `tray_delay` late (see
/// `LinuxTray::with_delay`).
pub fn linux_platform(
    waker: Waker,
    tray_delay: Duration,
) -> Result<(Platform, Arc<pw::Pw>), String> {
    let events = EventQueue::new(waker.clone());
    let pw = Arc::new(pw::Pw::start(events.clone()).map_err(|e| format!("PipeWire: {e}"))?);
    let platform = Platform {
        wording: Wording::Linux,
        audio: Box::new(audio::LinuxAudio::new(pw.clone(), events)),
        volume: Box::new(volume::LinuxVolume::new(pw.clone())),
        tone: Box::new(tone::LinuxTestTone::new(pw.clone())),
        activity: Box::new(activity::LinuxActivity::new(pw.clone())),
        system: Box::new(system::LinuxSystem),
        tray: Box::new(tray::LinuxTray::with_delay(waker, tray_delay)),
    };
    Ok((platform, pw))
}
