//! Transposed direct form II biquad with RBJ cookbook coefficients.
//! Coefficients and state are f64: with f32 state the low crossovers, far below the sample
//! rate, added noise that grew 6 dB per doubling of the rate (THD+N -80 dB at 100 Hz and
//! 192 kHz, now about -140 dB at every rate). The state is flushed to zero below
//! `denormal::FLUSH` so a decay never runs through subnormals.

use crate::denormal::FLUSH;

#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn from_raw(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0 }
    }

    fn trig(fc: f64, fs: f64, q: f64) -> (f64, f64, f64) {
        let w0 = 2.0 * std::f64::consts::PI * fc / fs;
        (w0.cos(), w0.sin(), w0.sin() / (2.0 * q))
    }

    /// Pass-through section (`y = x`).
    pub fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    /// Section with zero output (`y = 0`).
    pub fn zero() -> Self {
        Self { b0: 0.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    pub fn lowpass(fc: f64, fs: f64, q: f64) -> Self {
        let (c, _s, alpha) = Self::trig(fc, fs, q);
        Self::from_raw((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    pub fn highpass(fc: f64, fs: f64, q: f64) -> Self {
        let (c, _s, alpha) = Self::trig(fc, fs, q);
        Self::from_raw((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    pub fn allpass(fc: f64, fs: f64, q: f64) -> Self {
        let (c, _s, alpha) = Self::trig(fc, fs, q);
        Self::from_raw(1.0 - alpha, -2.0 * c, 1.0 + alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let xd = x as f64;
        let y = self.b0 * xd + self.z1;
        self.z1 = self.b1 * xd - self.a1 * y + self.z2;
        self.z2 = self.b2 * xd - self.a2 * y;
        // Both together: flushing one alone re-excites the other and sustains a limit cycle
        // just above the threshold.
        if self.z1.abs() < FLUSH && self.z2.abs() < FLUSH {
            self.z1 = 0.0;
            self.z2 = 0.0;
        }
        y as f32
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_never_goes_subnormal_while_decaying() {
        let mut b = Biquad::lowpass(177.0, 48000.0, std::f64::consts::FRAC_1_SQRT_2);
        b.process(1.0);
        for i in 0..480_000 {
            let y = b.process(0.0);
            assert!(!b.z1.is_subnormal() && !b.z2.is_subnormal() && !y.is_subnormal(), "sample {i}");
        }
        assert!(b.z1 == 0.0 && b.z2 == 0.0, "state {} {}", b.z1, b.z2);
    }
}
