//! AudioCurve egui app: engine wrapper and platform abstraction.

pub mod engine;
pub mod i18n;
pub mod lifecycle;
pub mod migrate_swift;
pub mod model;
pub mod platform;
#[cfg(feature = "screenshots")]
pub mod screenshots;
pub mod ui;

/// The version the app was built as (`AUDIOCURVE_VERSION`, set by the Makefile and
/// `scripts/package-linux.sh`), or "dev" in a plain cargo build.
pub const VERSION: &str = env!("AUDIOCURVE_VERSION");
