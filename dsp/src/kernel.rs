//! Processing chain (`Dsp`) and the FFI object (`Handle`).

use crate::bands::BAND_COUNT;
use crate::classifier::Classifier;
use crate::compressor::{BandCompressor, Timing, blend_timing};
use crate::denormal::{FtzGuard, flush_f64};
use crate::filterbank::{BandBuffers, Filterbank};
use crate::limiter::{soft_knee_db, Limiter};
use crate::meters::{AtomicMeters, MeterState, ReductionMeter};
use crate::params::{Meters, Params};
use crate::spectrum::{Capture, Reader, Spectrum};
use crate::triple::TripleBuffer;
use std::cell::UnsafeCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Output-gain smoothing time constant: 20/3 ms.
const GAIN_TAU_S: f64 = 0.020 / 3.0;
/// The summed band-output budget sits this far below the MPO. It leaves room for the
/// crest factor of real signals (the budget is a short-term power level), so the
/// broadband limiter only catches brief peaks instead of ducking the whole mix.
const BAND_CEILING_MARGIN_DB: f64 = 6.0;
/// The bands are delayed by this much after analysis, so the budget attenuation has
/// ramped in by the time a peak reaches the output (no overshoot for the broadband
/// limiter to clamp, which is heard as distortion on dense treble).
const BUDGET_LOOKAHEAD_S: f64 = 0.003;
/// Smoothing of the per-band budget attenuation; the attack completes within the lookahead.
const BUDGET_ATTACK_S: f64 = BUDGET_LOOKAHEAD_S / 3.0;
const BUDGET_RELEASE_S: f64 = 0.3;
/// Width of the soft knee around the budget (dB): the summed band output is eased
/// toward the budget from KNEE/2 below it instead of hitting a hard wall.
const BUDGET_KNEE_DB: f64 = 6.0;


struct Ear {
    /// Budget attenuation per band (dB, >= 0), smoothed so it never steps from one sample
    /// to the next: an instant per-sample cap modulates dense treble (distorted guitar,
    /// sibilants) and is heard as distortion.
    atten: [f64; BAND_COUNT],
    atten_attack: f64,
    atten_release: f64,
    /// Lookahead delay lines for the band signal and its WDRC gain (one ring per band).
    delay_band: Vec<Vec<f32>>,
    delay_gain: Vec<Vec<f32>>,
    delay_pos: usize,
    bank: Filterbank,
    bufs: BandBuffers,
    comps: Vec<BandCompressor>,
    /// Per-band, per-sample WDRC gain (dB) from the analysis pass.
    gains: Vec<Vec<f32>>,
    /// Per-band, per-sample MPO detector level (dB).
    levels: Vec<Vec<f32>>,
}

/// Water-filling: given band output powers `p` (linear) whose sum exceeds `budget`,
/// returns the per-band cap `c` such that `sum(min(p_i, c)) == budget`. Bands below `c`
/// are untouched, so a loud band is limited without ducking the quiet ones.
fn water_level(p: &[f64; BAND_COUNT], budget: f64) -> f64 {
    let mut s = *p;
    // Descending insertion sort (12 elements, no allocation).
    for i in 1..BAND_COUNT {
        let mut j = i;
        while j > 0 && s[j - 1] < s[j] {
            s.swap(j - 1, j);
            j -= 1;
        }
    }
    // With the k largest bands capped at c: k*c + sum(rest) = budget.
    let mut rest: f64 = s.iter().sum();
    for k in 1..=BAND_COUNT {
        rest -= s[k - 1];
        let c = (budget - rest) / k as f64;
        let next = if k < BAND_COUNT { s[k] } else { 0.0 };
        if c >= next {
            return c.max(0.0);
        }
    }
    0.0
}

impl Ear {
    fn new(fs: f64, max_frames: usize) -> Self {
        Self {
            atten: [0.0; BAND_COUNT],
            atten_attack: 1.0 - (-1.0 / (BUDGET_ATTACK_S * fs)).exp(),
            atten_release: 1.0 - (-1.0 / (BUDGET_RELEASE_S * fs)).exp(),
            delay_band: (0..BAND_COUNT).map(|_| vec![0.0; Self::lookahead(fs)]).collect(),
            delay_gain: (0..BAND_COUNT).map(|_| vec![0.0; Self::lookahead(fs)]).collect(),
            delay_pos: 0,
            bank: Filterbank::new(fs),
            bufs: BandBuffers::new(max_frames),
            comps: (0..BAND_COUNT).map(|_| BandCompressor::new(fs)).collect(),
            gains: (0..BAND_COUNT).map(|_| vec![0.0; max_frames]).collect(),
            levels: (0..BAND_COUNT).map(|_| vec![0.0; max_frames]).collect(),
        }
    }

    /// Lookahead in frames (at least 1).
    fn lookahead(fs: f64) -> usize {
        ((BUDGET_LOOKAHEAD_S * fs).round() as usize).max(1)
    }

    fn reset(&mut self) {
        self.atten = [0.0; BAND_COUNT];
        for d in self.delay_band.iter_mut().chain(self.delay_gain.iter_mut()) {
            d.fill(0.0);
        }
        self.delay_pos = 0;
        self.bank.reset();
        for c in &mut self.comps {
            c.reset();
        }
    }

    /// Split, compress every band and sum back into `x` (len <= max_frames).
    /// `ceiling_dbfs` is the total output budget of all bands together (same dB scale
    /// as the band detectors); when the bands' predicted output exceeds it, the loudest
    /// bands are capped (water-filling) and the rest pass unchanged.
    /// Returns the deepest broadband-equivalent budget reduction in this block (dB, >= 0).
    fn run(&mut self, x: &mut [f32], speech: &[crate::params::BandFitting; BAND_COUNT],
           music: &[crate::params::BandFitting; BAND_COUNT], weight: f64, timing: &Timing, ceiling_dbfs: f64) -> f32 {
        self.bank.split(x, &mut self.bufs);
        let n = x.len();
        for i in 0..BAND_COUNT {
            self.comps[i].analyze(&self.bufs.bands[i][..n], &speech[i], &music[i], weight, timing,
                                  &mut self.gains[i][..n], &mut self.levels[i][..n]);
        }
        let budget_db = ceiling_dbfs;
        // Below the knee's start (budget - knee/2) nothing is touched: cheap test before any log.
        let knee_floor = 10f64.powf((budget_db - BUDGET_KNEE_DB / 2.0) / 10.0);
        let mut p = [0f64; BAND_COUNT];
        let (ca, cr) = (self.atten_attack, self.atten_release);
        let dlen = self.delay_band[0].len();
        let mut max_red = 0.0f64;
        for t in 0..n {
            let d = self.delay_pos;
            let mut total = 0.0;
            for i in 0..BAND_COUNT {
                p[i] = 10f64.powf((self.levels[i][t] + self.gains[i][t]) as f64 / 10.0);
                total += p[i];
            }
            let cap = if total > knee_floor {
                let t = soft_knee_db(10.0 * total.log10(), budget_db, BUDGET_KNEE_DB);
                water_level(&p, 10f64.powf(t / 10.0))
            } else {
                f64::INFINITY
            };
            let mut y = 0.0f64;
            for i in 0..BAND_COUNT {
                let target = if p[i] > cap { 10.0 * (p[i] / cap).log10() } else { 0.0 };
                let a = &mut self.atten[i];
                *a = flush_f64(*a + (target - *a) * if target > *a { ca } else { cr });
                // Apply to the delayed sample: the attenuation already saw what is coming.
                let (xb, gb) = (self.delay_band[i][d], self.delay_gain[i][d]);
                self.delay_band[i][d] = self.bufs.bands[i][t];
                self.delay_gain[i][d] = self.gains[i][t];
                let g = gb as f64 - *a;
                y += xb as f64 * 10f64.powf(g / 20.0);
            }
            x[t] = y as f32;
            // Metering only: total predicted power before vs after the attenuation, sampled
            // every 16th frame to keep the extra exp() calls cheap.
            if t % 16 == 0 && total > 0.0 {
                let after: f64 = (0..BAND_COUNT).map(|i| p[i] * 10f64.powf(-self.atten[i] / 10.0)).sum();
                if after > 0.0 {
                    max_red = max_red.max(10.0 * (total / after).log10());
                }
            }
            self.delay_pos = if d + 1 == dlen { 0 } else { d + 1 };
        }
        max_red as f32
    }
}

/// A gain in dB, smoothed per sample (tau 20/3 ms) so changes never click.
struct SmoothGain {
    db: f64,
    init: bool,
    alpha: f64,
}

impl SmoothGain {
    fn new(fs: f64) -> Self {
        Self { db: 0.0, init: false, alpha: 1.0 - (-1.0 / (GAIN_TAU_S * fs)).exp() }
    }

    fn reset(&mut self) {
        self.init = false;
    }

    fn apply(&mut self, target_db: f64, l: &mut [f32], r: &mut [f32]) {
        if !self.init {
            self.db = target_db;
            self.init = true;
        }
        if self.db == target_db && target_db == 0.0 {
            return;
        }
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            if (target_db - self.db).abs() > 1e-6 {
                self.db += self.alpha * (target_db - self.db);
            } else {
                self.db = target_db;
            }
            let g = 10f64.powf(self.db / 20.0) as f32;
            *a *= g;
            *b *= g;
        }
    }
}

/// Crossfade between the processed band output and the input delayed by the band lookahead,
/// so turning processing on or off never clicks and never changes the timing. It runs before
/// the limiter, so the ceiling covers the finished mix during the whole fade.
struct Activity {
    ring: [Vec<f32>; 2],
    // Truncated Hilbert transformer centred on the delayed dry sample.
    // Only odd taps are nonzero and the opposite taps are antisymmetric.
    hilbert: Vec<f32>,
    // Joint stereo statistics and a shared rotation preserve channel balance.
    dry_power: f64,
    wet_power: f64,
    cross: f64,
    turn: f64,
    previous: [f64; 4],
    alpha: f64,
    direction: f32,
    pos: usize,
    dry: [Vec<f32>; 2],
    /// Fade position in samples, 0 (dry) ..= `fade_len` (processed). An integer, so the fade
    /// lasts exactly `fade_len` samples at every rate (an f32 step sum ends early).
    k: u32,
    fade_len: u32,
    /// Per sample of the last `mix`: it is under the ceiling. True while any processed sound is
    /// in the mix, and until the last input taken in during the fade has left it.
    protect: Vec<bool>,
    /// Samples left to protect once the mix is dry.
    tail: usize,
    init: bool,
}

impl Activity {
    const FADE_S: f64 = 0.050;

    fn new(fs: f64, max_frames: usize, latency: usize) -> Self {
        Self {
            ring: [vec![0.0; 2 * latency + 1], vec![0.0; 2 * latency + 1]],
            // Keep the full 3 ms on each side. Tapering this short kernel
            // would suppress the quadrature component around 80 Hz.
            hilbert: (1..=latency).step_by(2)
                .map(|k| (std::f64::consts::FRAC_2_PI / k as f64) as f32).collect(),
            dry_power: 0.0,
            wet_power: 0.0,
            cross: 0.0,
            turn: 0.0,
            previous: [0.0; 4],
            alpha: 1.0 - (-1.0 / (0.010 * fs)).exp(),
            direction: 1.0,
            pos: 0,
            dry: [vec![0.0; max_frames], vec![0.0; max_frames]],
            k: 0,
            fade_len: ((Self::FADE_S * fs).round() as u32).max(1),
            protect: vec![false; max_frames],
            tail: 0,
            init: false,
        }
    }

    fn reset(&mut self) {
        for r in &mut self.ring {
            r.fill(0.0);
        }
        self.pos = 0;
        self.dry_power = 0.0;
        self.wet_power = 0.0;
        self.cross = 0.0;
        self.turn = 0.0;
        self.previous = [0.0; 4];
        self.tail = 0;
        self.init = false;
    }

    /// Keep a copy of the (sanitized) input before processing.
    fn capture(&mut self, l: &[f32], r: &[f32]) {
        self.dry[0][..l.len()].copy_from_slice(l);
        self.dry[1][..r.len()].copy_from_slice(r);
    }

    // A linear fade cancels a tone when the crossover tree rotates it by
    // half a cycle. Measure opposition and the sense of rotation.
    fn observe(&mut self, dry_l: f32, dry_r: f32, wet_l: f32, wet_r: f32) {
        let [a, b, c, d] = self.previous;
        let [x, y, u, v] = [dry_l, dry_r, wet_l, wet_r].map(f64::from);
        let update = |old, new| flush_f64(old + self.alpha * (new - old));
        self.dry_power = update(self.dry_power, x * x + y * y);
        self.wet_power = update(self.wet_power, u * u + v * v);
        self.cross = update(self.cross, x * u + y * v);
        self.turn = update(self.turn, a * u + b * v - c * x - d * y);
        self.previous = [x, y, u, v];
    }

    fn quadrature(&self, channel: usize, center: usize) -> f32 {
        let ring = &self.ring[channel];
        let n = ring.len();
        let mut sum = 0.0;
        for (i, &tap) in self.hilbert.iter().enumerate() {
            let k = 2 * i + 1;
            let a = if center >= k { center - k } else { center + n - k };
            let b = if center + k < n { center + k } else { center + k - n };
            sum += tap * (ring[a] - ring[b]);
        }
        sum
    }

    /// Mix the processed `l`/`r` with the delayed dry input, and set `protect`.
    fn mix(&mut self, active: bool, l: &mut [f32], r: &mut [f32]) {
        let target = if active { self.fade_len } else { 0 };
        if !self.init {
            self.k = target;
            self.init = true;
        }
        let len = self.ring[0].len();
        for i in 0..l.len() {
            let p = self.pos;
            self.ring[0][p] = self.dry[0][i];
            self.ring[1][p] = self.dry[1][i];
            let delay = len / 2;
            let o = if p >= delay { p - delay } else { p + len - delay };
            let (dl, dr) = (self.ring[0][o], self.ring[1][o]);
            self.pos = if p + 1 == len { 0 } else { p + 1 };
            self.observe(dl, dr, l[i], r[i]);
            // Hold the sign through the fade, including reversals, so phase
            // estimates near 180 degrees cannot flip the correction abruptly.
            if self.k == 0 || self.k == self.fade_len {
                self.direction = if self.turn < 0.0 { -1.0 } else { 1.0 };
            }
            if self.k < target {
                self.k += 1;
            } else if self.k > target {
                self.k -= 1;
            }
            self.protect[i] = self.k > 0 || self.tail > 0;
            // The fade's last sample is dry already, and its input leaves `delay` samples later.
            self.tail = if self.k > 0 { delay + 1 } else { self.tail.saturating_sub(1) };
            if self.k < self.fade_len {
                let g = self.k as f32 / self.fade_len as f32;
                l[i] = g * l[i] + (1.0 - g) * dl;
                r[i] = g * r[i] + (1.0 - g) * dr;
                if self.k > 0 && self.dry_power > 1e-24 && self.wet_power > 1e-24 {
                    // Weight by the actual contribution of each path: with
                    // +12 dB gain, cancellation is near 20% wet, not 50%.
                    let dry = self.dry_power.sqrt();
                    let wet = self.wet_power.sqrt();
                    let corr = (self.cross / (dry * wet)).clamp(-1.0, 1.0) as f32;
                    let a = (1.0 - g) as f64 * dry;
                    let b = g as f64 * wet;
                    let share = (b / (a + b)) as f32;
                    // Equal power for uncorrelated paths, unity for coherent
                    // paths. Normalisation stays bounded by sqrt(2).
                    let t = 2.0 * share * (1.0 - share);
                    let scale = (1.0 - t * (1.0 - corr.abs())).sqrt().recip();
                    // Bridge opposing phases in quadrature. The band
                    // lookahead supplies the future half of the FIR.
                    if corr < 0.0 {
                        let opposition = -corr * (1.0 - corr) * 0.5;
                        let amount = self.direction * opposition * 4.0 * share * (1.0 - g);
                        l[i] += amount * self.quadrature(0, o);
                        r[i] += amount * self.quadrature(1, o);
                    }
                    l[i] *= scale;
                    r[i] *= scale;
                }
            }
        }
    }
}

struct Dsp {
    max_frames: usize,
    ears: [Ear; 2],
    limiter: Limiter,
    link_curve: Vec<f32>,
    link: Option<f64>,
    link_coef: f64,
    in_meter: MeterState,
    out_meter: MeterState,
    reduction: ReductionMeter,
    classifier: Classifier,
    input_gain: SmoothGain,
    output_gain: SmoothGain,
    activity: Activity,
}

impl Dsp {
    fn new(fs: f64, max_frames: usize) -> Self {
        let limiter = Limiter::new(fs, max_frames);
        Self {
            max_frames,
            ears: [Ear::new(fs, max_frames), Ear::new(fs, max_frames)],
            limiter,
            link_curve: vec![0.0; max_frames],
            link: None,
            link_coef: 1.0 - (-1.0 / (0.020 * fs)).exp(),
            in_meter: MeterState::new(fs),
            out_meter: MeterState::new(fs),
            reduction: ReductionMeter::new(fs),
            classifier: Classifier::new(fs),
            input_gain: SmoothGain::new(fs),
            output_gain: SmoothGain::new(fs),
            activity: Activity::new(fs, max_frames, Ear::lookahead(fs)),
        }
    }

    fn reset(&mut self) {
        self.in_meter.reset();
        self.out_meter.reset();
        self.reduction.reset();
        self.activity.reset();
        self.classifier.reset();
        for e in &mut self.ears {
            e.reset();
        }
        self.limiter.reset();
        self.link = None;
        self.input_gain.reset();
        self.output_gain.reset();
    }

    fn process(&mut self, p: &Params, meters: &AtomicMeters, capture: &Capture, l: &mut [f32], r: &mut [f32]) {
        // Output gain is applied after the bands, so it comes off the band ceiling.
        let limiter_on = p.limiter_enabled >= 0.5;
        // With the limiter off the band budget is off too (an infinite ceiling never engages).
        let band_ceiling = if limiter_on {
            p.mpo_dbfs.min(-1.0) - BAND_CEILING_MARGIN_DB - p.output_gain_db
        } else {
            f64::INFINITY
        };
        let mut pos = 0;
        let total = l.len();
        while pos < total {
            let end = (pos + self.max_frames).min(total);
            let (cl, cr) = (&mut l[pos..end], &mut r[pos..end]);
            pos = end;
            for s in cl.iter_mut().chain(cr.iter_mut()) {
                if !s.is_finite() {
                    *s = 0.0;
                }
            }
            self.activity.capture(cl, cr);
            // Input level first: the In meter and spectrum show what the bands actually get.
            self.input_gain.apply(p.input_gain_db, cl, cr);
            let base = capture.position();
            capture.put_in(base, cl, cr);
            let (rms, peak) = self.in_meter.update(cl, cr);
            meters.store_in(rms, peak);
            // The bands run per classifier frame: a frame uses the speech value decided by the
            // frames before it, so when the weight changes depends on the signal's timeline,
            // never on the host's block size.
            let (mut red_l, mut red_r) = (0f32, 0f32);
            let mut s = 0;
            while s < cl.len() {
                let e = (s + self.classifier.frames_to_boundary()).min(cl.len());
                let speech = self.classifier.speech() as f64;
                let weight = if p.auto_mode >= 0.5 { speech } else if p.speech_weight.is_nan() { 1.0 } else { p.speech_weight.clamp(0.0, 1.0) };
                // Link only the final limiter. Follow Auto on the classifier
                // timeline and smooth manual mode changes over 20 ms.
                let target = 0.25 * (1.0 - weight);
                let link = self.link.get_or_insert(target);
                for v in &mut self.link_curve[s..e] {
                    *link = flush_f64(*link + (target - *link) * self.link_coef);
                    *v = *link as f32;
                }
                let timing = blend_timing(weight);
                self.classifier.process(&cl[s..e], &cr[s..e]);
                // pre_process: identity (reserved for v2)
                red_l = red_l.max(self.ears[0].run(&mut cl[s..e], &p.left, &p.music_left, weight, &timing, band_ceiling));
                red_r = red_r.max(self.ears[1].run(&mut cr[s..e], &p.right, &p.music_right, weight, &timing, band_ceiling));
                s = e;
            }
            meters.store_speech(self.classifier.speech());
            self.output_gain.apply(p.output_gain_db, cl, cr);
            // Defence in depth: never feed a non-finite value to the limiter. Drop the
            // chunk and restart every filter/envelope from a clean state.
            if cl.iter().chain(cr.iter()).any(|v| !v.is_finite()) {
                self.reset();
                cl.fill(0.0);
                cr.fill(0.0);
            }
            self.activity.mix(p.active >= 0.5, cl, cr);
            let protect = &self.activity.protect[..cl.len()];
            if limiter_on {
                self.limiter.process_protected(cl, cr, p.mpo_dbfs, &self.link_curve[..cl.len()], protect);
            } else {
                self.limiter.process_bypass(cl, cr, protect);
            }
            // The bands' reduction is not heard once their sound has left the mix.
            if !protect.contains(&true) {
                (red_l, red_r) = (0.0, 0.0);
            }
            let (rms, peak) = self.out_meter.update(cl, cr);
            meters.store_out(rms, peak);
            let lim = self.limiter.last_reduction_db();
            let red = self.reduction.update([red_l + lim[0], red_r + lim[1]], cl.len());
            meters.store_reduction(red);
            capture.put_out(base, cl, cr);
            capture.publish(base, cl.len());
        }
    }
}

/// FFI object (`ac_kernel`).
pub struct Handle {
    params: TripleBuffer<Params>,
    /// Held while `params` is written. The audio thread never takes it.
    writer: Mutex<()>,
    meters: AtomicMeters,
    capture: Capture,
    reader: Mutex<Reader>,
    dsp: UnsafeCell<Dsp>,
    latency: u32,
    bypass: AtomicBool,
}

// SAFETY: `params` is written under `writer` and read only in `process`, `meters` and `bypass`
// are atomic, and `dsp` is only touched from the (single) audio thread via the unsafe
// `process`/`reset` whose contract requires that.
unsafe impl Sync for Handle {}
unsafe impl Send for Handle {}

impl Handle {
    pub fn new(fs: f64, max_frames: usize) -> Option<Box<Handle>> {
        if !(fs.is_finite() && (8000.0..=384000.0).contains(&fs)) || !(1..=16384).contains(&max_frames) {
            return None;
        }
        let dsp = Dsp::new(fs, max_frames);
        let latency = (dsp.limiter.latency_frames() + Ear::lookahead(fs)) as u32;
        Some(Box::new(Handle {
            params: TripleBuffer::new(Params::unity()),
            writer: Mutex::new(()),
            meters: AtomicMeters::new(),
            capture: Capture::new(),
            reader: Mutex::new(Reader::new(fs)),
            dsp: UnsafeCell::new(dsp),
            latency,
            bypass: AtomicBool::new(false),
        }))
    }

    /// Publishes `p` if it is valid (`Params::is_valid`) and returns whether it did; an invalid
    /// block is ignored whole, so the last valid one (or the defaults) stays in force. Any
    /// thread but the audio thread: writers wait for each other.
    pub fn set_params(&self, p: &Params) -> bool {
        let ok = p.is_valid();
        if ok {
            let _writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: the lock keeps every other writer out.
            unsafe { self.params.write(*p) };
        }
        ok
    }

    /// Processes `min(l.len(), r.len())` frames in place.
    ///
    /// # Safety
    /// Call from at most one thread at a time (the audio thread); not concurrently with `reset`.
    pub unsafe fn process(&self, l: &mut [f32], r: &mut [f32]) {
        debug_assert_eq!(l.len(), r.len());
        let n = l.len().min(r.len());
        let _ftz = FtzGuard::new();
        // SAFETY: the only reader, and the caller contract allows one `process` at a time.
        let mut p = unsafe { self.params.read() };
        if self.bypass.load(Ordering::Relaxed) {
            p.active = 0.0;
        }
        // SAFETY: exclusive access guaranteed by the caller contract.
        let dsp = unsafe { &mut *self.dsp.get() };
        dsp.process(&p, &self.meters, &self.capture, &mut l[..n], &mut r[..n]);
    }

    /// Host bypass: overrides `Params::active` with "inactive" while on, so the switch uses
    /// the same latency-compensated, ceiling-protected crossfade. Lock-free, any thread.
    pub fn set_bypass(&self, on: bool) {
        self.bypass.store(on, Ordering::Relaxed);
    }

    pub fn latency_frames(&self) -> u32 {
        self.latency
    }

    pub fn meters(&self) -> Meters {
        self.meters.load()
    }

    /// Latest input/output spectrum (UI thread; allocation-free after construction, but it
    /// takes a mutex and runs four FFTs, so never call it from the audio thread).
    pub fn read_spectrum(&self, out: &mut Spectrum) {
        let mut r = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        r.read(&self.capture, out);
    }

    pub fn spectrum(&self) -> Spectrum {
        let mut s = Spectrum::default();
        self.read_spectrum(&mut s);
        s
    }

    /// # Safety
    /// Same contract as `process`.
    pub unsafe fn reset(&self) {
        // SAFETY: exclusive access guaranteed by the caller contract.
        unsafe { (*self.dsp.get()).reset() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_set_params_never_tears() {
        let block = |v: f64| {
            let mut p = Params::unity();
            let fit = crate::params::BandFitting { gain_soft_db: v, gain_loud_db: v, compression_ratio: v };
            (p.left, p.right, p.music_left, p.music_right) = ([fit; BAND_COUNT], [fit; BAND_COUNT], [fit; BAND_COUNT], [fit; BAND_COUNT]);
            (p.input_gain_db, p.output_gain_db) = (v, v);
            p
        };
        let (a, b) = (block(1.0), block(2.0));
        let h = Handle::new(48000.0, 64).unwrap();
        h.set_params(&a);
        let writing = std::sync::atomic::AtomicU32::new(2);
        std::thread::scope(|s| {
            for p in [&a, &b] {
                let (h, writing) = (&h, &writing);
                s.spawn(move || {
                    for _ in 0..200_000 {
                        h.set_params(p);
                    }
                    writing.fetch_sub(1, Ordering::Release);
                });
            }
            let mut torn = 0;
            while writing.load(Ordering::Acquire) > 0 {
                // SAFETY: the only reader; nothing calls `process`.
                let p = unsafe { h.params.read() };
                torn += u32::from(p != a && p != b);
            }
            assert_eq!(torn, 0);
        });
    }

    #[test]
    fn soft_knee_shape() {
        assert_eq!(soft_knee_db(-20.0, -10.0, 6.0), -20.0);
        assert_eq!(soft_knee_db(-13.0, -10.0, 6.0), -13.0);
        assert!((soft_knee_db(-7.0, -10.0, 6.0) + 10.0).abs() < 1e-12);
        assert_eq!(soft_knee_db(0.0, -10.0, 6.0), -10.0);
        let mid = soft_knee_db(-10.0, -10.0, 6.0);
        assert!((mid + 10.75).abs() < 1e-12, "{mid}");
        let mut prev = f64::NEG_INFINITY;
        for i in 0..200 {
            let y = soft_knee_db(-20.0 + i as f64 * 0.1, -10.0, 6.0);
            assert!(y >= prev && y <= -10.0);
            prev = y;
        }
    }

    #[test]
    fn budget_attenuation_never_goes_subnormal_in_silence() {
        let fs = 8000.0;
        let mut e = Ear::new(fs, 64);
        let fit = [crate::params::BandFitting { gain_soft_db: 20.0, gain_loud_db: 20.0, compression_ratio: 1.0 }; BAND_COUNT];
        let t = crate::compressor::blend_timing(1.0);
        let mut tone: Vec<f32> = (0..64).map(|i| (0.9 * (i as f64 * 0.7).sin()) as f32).collect();
        for _ in 0..125 {
            let mut x = tone.clone();
            e.run(&mut x, &fit, &fit, 1.0, &t, -20.0);
        }
        assert!(e.atten.iter().any(|&a| a > 1.0), "budget never engaged: {:?}", e.atten);
        tone.fill(0.0);
        for k in 0..(300 * 8000 / 64) {
            let mut x = tone.clone();
            e.run(&mut x, &fit, &fit, 1.0, &t, -20.0);
            assert!(e.atten.iter().all(|a| !a.is_subnormal()), "block {k}: {:?}", e.atten);
        }
        assert_eq!(e.atten, [0.0; BAND_COUNT]);
    }

    #[test]
    fn water_level_caps_only_loud_bands() {
        let mut p = [1.0f64; BAND_COUNT];
        p[10] = 100.0;
        p[11] = 50.0;
        // Ten quiet bands use 10 of a budget of 30, so the two loud ones share 20.
        let c = water_level(&p, 30.0);
        assert!((c - 10.0).abs() < 1e-9, "{c}");
        let used: f64 = p.iter().map(|&v| v.min(c)).sum();
        assert!((used - 30.0).abs() < 1e-9);
    }

    #[test]
    fn water_level_when_budget_below_quiet_floor() {
        let p = [4.0f64; BAND_COUNT];
        let c = water_level(&p, 12.0);
        assert!((c - 1.0).abs() < 1e-9, "{c}");
    }
}
