//! `repr(C)` parameter and meter types shared with Swift, plus the static gain curve.

use crate::bands::BAND_COUNT;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandFitting {
    pub gain_soft_db: f64,
    pub gain_loud_db: f64,
    pub compression_ratio: f64,
}

impl BandFitting {
    pub(crate) fn is_fixed(&self) -> bool {
        self.compression_ratio == 1.0 && self.gain_soft_db == self.gain_loud_db
    }

    pub const UNITY: Self = Self { gain_soft_db: 0.0, gain_loud_db: 0.0, compression_ratio: 1.0 };
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Speech fitting per ear.
    pub left: [BandFitting; BAND_COUNT],
    pub right: [BandFitting; BAND_COUNT],
    /// Music fitting per ear.
    pub music_left: [BandFitting; BAND_COUNT],
    pub music_right: [BandFitting; BAND_COUNT],
    pub mpo_dbfs: f64,
    pub output_gain_db: f64,
    /// Used when `auto_mode < 0.5`: 1.0 = Speech (speech fitting, slow detector 40/400 ms), 0.0 =
    /// Music (music fitting, slow detector 50/1500 ms; fast detector 2/50 ms in both, jump 8 dB); values between blend. In Auto the classifier output replaces it.
    pub speech_weight: f64,
    /// 1.0 = band budget and lookahead limiter on; 0.0 = both off (output only
    /// hard-clamped at 0 dBFS). For listening experiments.
    pub limiter_enabled: f64,
    /// Gain (dB) before the bands: how hard the input drives the compressors. Applied before
    /// the In meter and spectrum, so those show what the bands get.
    pub input_gain_db: f64,
    /// 1.0 = Auto: fitting and attack/release glide between Music and Speech following the
    /// speech/music classifier; 0.0 = use `speech_weight`.
    pub auto_mode: f64,
    /// 1.0 = processing on; 0.0 = pass the input through unchanged (same latency), e.g.
    /// while an output device the user did not enable is in use. Changes crossfade over 50 ms.
    pub active: f64,
}

impl Params {
    pub fn unity() -> Self {
        Self {
            left: [BandFitting::UNITY; BAND_COUNT],
            right: [BandFitting::UNITY; BAND_COUNT],
            music_left: [BandFitting::UNITY; BAND_COUNT],
            music_right: [BandFitting::UNITY; BAND_COUNT],
            mpo_dbfs: -3.0,
            output_gain_db: 0.0,
            speech_weight: 1.0,
            limiter_enabled: 1.0,
            input_gain_db: 0.0,
            auto_mode: 0.0,
            active: 1.0,
        }
    }

    /// Whether the kernel accepts this block. Every value must be finite and every compression
    /// ratio positive; the one exception is a NaN `speech_weight`, which documents "Speech".
    /// An invalid block is rejected whole, so the last valid settings stay in force.
    pub fn is_valid(&self) -> bool {
        let bands = [&self.left, &self.right, &self.music_left, &self.music_right];
        let fittings_ok = bands.iter().flat_map(|b| b.iter()).all(|f| {
            f.gain_soft_db.is_finite() && f.gain_loud_db.is_finite()
                && f.compression_ratio.is_finite() && f.compression_ratio > 0.0
        });
        let values = [self.mpo_dbfs, self.output_gain_db, self.limiter_enabled, self.input_gain_db,
                      self.auto_mode, self.active];
        fittings_ok && values.iter().all(|v| v.is_finite())
            && (self.speech_weight.is_finite() || self.speech_weight.is_nan())
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meters {
    pub in_rms_db: [f32; 2],
    pub in_peak_db: [f32; 2],
    pub out_rms_db: [f32; 2],
    pub out_peak_db: [f32; 2],
    /// How much the safety stage (band budget + limiter) currently lowers each ear (dB, >= 0).
    pub reduction_db: [f32; 2],
    /// Classifier output, 0 = music … 1 = speech (always computed; used in Auto mode).
    pub speech: f32,
}

/// Static gain curve (dB) for an input level in dBFS.
/// Fixed EQ bands are linear at every level. Dynamic speech bands expand
/// below -75 dBFS by at most one third of the soft boost (18 dB max).
/// Music skips this expansion.
/// Above -60: `gain_soft_db + (L + 60) * (1/CR - 1)`, but never below `gain_loud_db` (when that
/// is the lower one). With the prescribed ratio the loud gain is reached at 0 dBFS; a higher
/// ratio only reaches it earlier.
pub fn gain_db(b: &BandFitting, level_dbfs: f64) -> f64 {
    if b.is_fixed() {
        b.gain_soft_db
    } else if level_dbfs < -75.0 {
        let limit = (b.gain_soft_db / 3.0).clamp(0.0, 18.0);
        b.gain_soft_db - (-75.0 - level_dbfs).min(limit)
    } else if level_dbfs <= -60.0 {
        b.gain_soft_db
    } else {
        let g = b.gain_soft_db + (level_dbfs + 60.0) * (1.0 / b.compression_ratio - 1.0);
        g.max(b.gain_loud_db.min(b.gain_soft_db))
    }
}
