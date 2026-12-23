//! Everything platform-specific, behind traits. The model and UI only see these.

pub mod autostart;
pub mod events;
pub mod fake;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod output_identity;
pub mod sink_policy;
pub mod tone_guard;

use std::collections::BTreeMap;

use audiocurve_core::outputs::OutputDevice;
use audiocurve_core::profile::Ear;
use audiocurve_core::route::RouteBuilder;
use audiocurve_core::volume::{ElementRestore, VolumeSnapshot};
use uuid::Uuid;

use crate::engine::SharedEngine;
use crate::model::menu::{MenuAction, MenuItem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformEvent {
    OutputsChanged,
    SampleRateChanged,
    /// The route failed to start or its IO panicked (or kept stalling): counts toward the
    /// controller's death latch.
    RenderFailed {
        route_id: Uuid,
    },
    /// The running route's IO stopped calling back mid-run (as it can around sleep and wake):
    /// rebuild it, without counting toward the death latch.
    RouteStalled {
        route_id: Uuid,
    },
    CaptureLooksDenied,
    /// The running route's input carried sound: capture is permitted.
    CaptureWorks,
}

pub trait Audio {
    fn outputs(&self) -> Vec<OutputDevice>;
    fn current_output(&self) -> Option<OutputDevice>;
    fn route_builder(&self, engine: SharedEngine) -> Box<dyn RouteBuilder>;
    fn poll_events(&mut self) -> Vec<PlatformEvent>;
}

pub trait Volume {
    fn snapshot(&self, uid: &str) -> Option<VolumeSnapshot>;
    /// Raises exactly the elements saved in `s` to max. False, with nothing raised, when the
    /// device's settable elements are others; false too when a volume did not reach max.
    fn set_max(&mut self, s: &VolumeSnapshot) -> bool;
    fn restore(&mut self, s: &VolumeSnapshot) -> BTreeMap<u32, ElementRestore>;
    fn is_muted(&self, uid: &str) -> bool;
    fn is_settable(&self, uid: &str) -> bool;
    /// False while the sound server is away: no write can arrive, so none should be tried.
    fn is_ready(&self) -> bool {
        true
    }
}

/// The real one renders core's `ToneSynth`.
pub trait TestTone {
    /// Starts a silent generator. `Ok` once the audio thread has asked it for sound; `Err` when
    /// that does not happen or the output cannot play each ear on its own.
    fn start(&mut self, uid: &str) -> Result<(), String>;
    fn play(&mut self, ear: Ear, frequency_hz: f64, level_dbfs: Option<f64>);
    /// The audio thread has rendered the latest `play` to its end (a silent one too). Stays false
    /// when the stream stalls or the tone never reached it.
    fn is_tone_finished(&self) -> bool;
    /// The generator is started and running (Swift `ToneGenerator.isRunning`).
    fn is_playing(&self) -> bool;
    fn stop(&mut self);
    fn sample_rate(&self, uid: &str) -> f64;
}

pub trait Activity {
    fn others_playing(&self) -> bool;
}

pub trait System {
    fn launch_at_login(&self) -> bool;
    fn set_launch_at_login(&mut self, on: bool) -> Result<(), String>;
    fn set_dock_icon(&mut self, shown: bool);
    fn open_capture_settings(&mut self);
    fn app_name(&self, bundle_id: &str) -> String;
}

/// The menu bar ear (Swift `MenuBarIcon`): filled while processing, outline when paused, in
/// Bypass or starting, crossed out when off or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayIconState {
    Active,
    Inactive,
    Problem,
}

/// The menu bar item and its menu.
pub trait Tray {
    fn set_menu(&mut self, items: &[MenuItem]);
    fn set_visible(&mut self, visible: bool);
    fn set_icon(&mut self, icon: TrayIconState);
    /// The menu items clicked since the last call.
    fn poll_actions(&mut self) -> Vec<MenuAction>;
    /// The desktop can show the icon now. On Linux it can stop or start being able to at any
    /// time (a StatusNotifier host comes and goes); elsewhere it always can.
    fn is_available(&self) -> bool {
        true
    }
}

/// How the user-visible text names the computer and the menu bar item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wording {
    /// "your Mac", "menu bar", "app icon".
    Mac,
    /// "your computer", "system tray", "application menu".
    Linux,
}

pub struct Platform {
    pub wording: Wording,
    pub audio: Box<dyn Audio>,
    pub volume: Box<dyn Volume>,
    pub tone: Box<dyn TestTone>,
    pub activity: Box<dyn Activity>,
    pub system: Box<dyn System>,
    pub tray: Box<dyn Tray>,
}
