//! What a hearing test tone may be, on every platform.

use std::ops::RangeInclusive;

use audiocurve_core::hearing_test::TestCalibration;

/// The test frequencies the cap table covers (Swift `ToneGenerator.frequencyRange`).
pub const FREQUENCY_RANGE: RangeInclusive<f64> = 125.0..=8000.0;

/// `Ok` if an output with this many channels can play to one ear at a time. On a mono output the
/// right ear's tones would be lost and count as missed.
pub fn check_channels(channels: u32) -> Result<(), String> {
    if channels >= 2 {
        Ok(())
    } else {
        Err(format!(
            "the output has {channels} channel(s), and the test needs one per ear"
        ))
    }
}

/// The tone actually played for a request: a non-finite level is silent, a frequency outside
/// `FREQUENCY_RANGE` plays as a silent 1 kHz tone, and the level never exceeds the cap.
pub fn sanitize(frequency_hz: f64, level_dbfs: Option<f64>) -> (f64, Option<f64>) {
    let mut level = level_dbfs;
    if level.is_some_and(|l| !l.is_finite()) {
        eprintln!("AudioCurve: non-finite tone level, playing silence");
        level = None;
    }
    let mut frequency = frequency_hz;
    if !frequency.is_finite() || !FREQUENCY_RANGE.contains(&frequency) {
        eprintln!("AudioCurve: tone frequency {frequency_hz} out of range, playing silence");
        frequency = 1000.0;
        level = None;
    }
    // First guard: never ask the synth for more than the cap (the sample clamp is the second).
    (
        frequency,
        level.map(|l| l.min(TestCalibration::cap_dbfs(frequency))),
    )
}
