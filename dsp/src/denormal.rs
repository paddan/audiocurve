//! Keeps subnormal numbers out of the realtime path. On x86 every operation on a subnormal
//! costs tens to hundreds of cycles, so a decaying filter or envelope can overload the audio
//! thread at the start of a pause. Two layers:
//! - every recursive state is flushed to zero below `FLUSH` (about -600 dB), whatever the
//!   floating-point mode of the host thread;
//! - on x86-64, `FtzGuard` also sets flush-to-zero and denormals-are-zero for one `process`
//!   call and restores the host's mode afterwards (the thread is shared with other plugins).

/// Magnitudes below this are flushed to zero; far below any audible or metered level.
pub const FLUSH: f64 = 1e-30;

#[inline]
pub fn flush_f32(v: f32) -> f32 {
    if v.abs() < FLUSH as f32 { 0.0 } else { v }
}

#[inline]
pub fn flush_f64(v: f64) -> f64 {
    if v.abs() < FLUSH { 0.0 } else { v }
}

/// Sets FTZ and DAZ in MXCSR while alive (x86-64 only; a no-op elsewhere).
pub struct FtzGuard {
    #[cfg(target_arch = "x86_64")]
    saved: u32,
}

#[cfg(target_arch = "x86_64")]
const FTZ_DAZ: u32 = (1 << 15) | (1 << 6);

impl FtzGuard {
    #[inline]
    pub fn new() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            let saved = mxcsr();
            set_mxcsr(saved | FTZ_DAZ);
            Self { saved }
        }
        #[cfg(not(target_arch = "x86_64"))]
        Self {}
    }
}

impl Default for FtzGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for FtzGuard {
    #[inline]
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        set_mxcsr(self.saved);
    }
}

/// The current MXCSR (x86-64 only).
#[cfg(target_arch = "x86_64")]
#[inline]
pub fn mxcsr() -> u32 {
    let mut v: u32 = 0;
    // SAFETY: stmxcsr only stores the control/status register to the given address.
    unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &mut v, options(nostack, preserves_flags)) };
    v
}

#[cfg(target_arch = "x86_64")]
#[inline]
fn set_mxcsr(v: u32) {
    // SAFETY: ldmxcsr loads a control word whose reserved bits come from a previous stmxcsr.
    unsafe { std::arch::asm!("ldmxcsr [{}]", in(reg) &v, options(nostack, readonly, preserves_flags)) };
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::*;

    #[test]
    fn guard_sets_and_restores_ftz_daz() {
        let before = mxcsr();
        {
            let _g = FtzGuard::new();
            assert_eq!(mxcsr() & FTZ_DAZ, FTZ_DAZ);
            let tiny = std::hint::black_box(f32::MIN_POSITIVE);
            assert_eq!(std::hint::black_box(tiny * 0.5), 0.0, "FTZ not active");
        }
        assert_eq!(mxcsr(), before);
    }
}
