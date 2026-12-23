mod support;
use assert_no_alloc::assert_no_alloc;
use audiocurve_dsp::*;
use support::*;

#[global_allocator]
static A: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

const FS: f64 = 48000.0;

fn fit(s: f64, l: f64, cr: f64) -> BandFitting {
    BandFitting { gain_soft_db: s, gain_loud_db: l, compression_ratio: cr }
}

fn run(p: &Params, l: &[f32], r: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) {
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(p);
    run_on(&h, l, r, block)
}

fn run_on(h: &Handle, l: &[f32], r: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (l.to_vec(), r.to_vec());
    for (a, b) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        unsafe { h.process(a, b) };
    }
    (l, r)
}

/// Selects the kernel time constants through `speech_weight`: attack 5 ms = Speech (slow 40/400 ms, fast 2/50 ms),
/// anything else = Music (slow 50/1500 ms, fast 2/50 ms). Both fitting sets get the speech fitting.
fn set_timing(p: &mut Params, attack_ms: f64) {
    p.music_left = p.left;
    p.music_right = p.right;
    p.speech_weight = if attack_ms == 5.0 { 1.0 } else { 0.0 };
}

fn max_abs(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn unity_is_transparent() {
    let x = sine(1000.0, -20.0, 1.0, FS);
    let (y, _) = run(&Params::unity(), &x, &x, 512);
    let d = level_dbfs(&y, 0.3, FS) + 20.0;
    println!("unity_is_transparent: {d:.3} dB error");
    assert!(d.abs() <= 0.5);
}

#[test]
fn linear_gain_per_band() {
    let mut p = Params::unity();
    p.left = [fit(20.0, 20.0, 1.0); 12];
    p.right = p.left;
    for f in CENTERS {
        let x = sine(f, -40.0, 1.5, FS);
        let (y, _) = run(&p, &x, &x, 512);
        let lv = level_dbfs(&y, 0.5, FS);
        println!("linear_gain_per_band {f}: {lv:.3} dBFS");
        assert!((lv + 20.0).abs() <= 1.0, "{f}: {lv}");
    }
}

#[test]
fn ears_independent() {
    let mut p = Params::unity();
    p.right = [fit(20.0, 20.0, 1.0); 12];
    let x = sine(1000.0, -40.0, 1.0, FS);
    let (l, r) = run(&p, &x, &x, 512);
    let (a, b) = (level_dbfs(&l, 0.3, FS), level_dbfs(&r, 0.3, FS));
    println!("ears_independent: L {a:.3} R {b:.3}");
    assert!((a + 40.0).abs() <= 0.5);
    assert!((b + 20.0).abs() <= 1.0);
}

#[test]
fn mpo_respected() {
    let mut p = Params::unity();
    p.left = [fit(60.0, 25.0, 4.5); 12];
    p.right = p.left;
    p.mpo_dbfs = -3.0;
    let x = noise(10f32.powf(-6.0 / 20.0), (2.0 * FS) as usize, 5);
    let (l, r) = run(&p, &x, &x, 512);
    let m = max_abs(&l).max(max_abs(&r));
    println!("mpo_respected: max {m} (limit {})", 10f32.powf(-3.0 / 20.0));
    assert!(m <= 10f32.powf(-3.0 / 20.0) + 1e-6);
}

#[test]
fn output_gain_applies() {
    let mut p = Params::unity();
    p.output_gain_db = -10.0;
    let x = sine(1000.0, -20.0, 1.0, FS);
    let (y, _) = run(&p, &x, &x, 512);
    let lv = level_dbfs(&y, 0.3, FS);
    println!("output_gain_applies: {lv:.3}");
    assert!((lv + 30.0).abs() <= 0.5);
}

#[test]
fn output_gain_cannot_exceed_ceiling() {
    let mut p = Params::unity();
    p.output_gain_db = 12.0;
    let x = noise(0.9, (2.0 * FS) as usize, 7);
    let (l, r) = run(&p, &x, &x, 512);
    let m = max_abs(&l).max(max_abs(&r));
    println!("output_gain_cannot_exceed_ceiling: max {m}");
    assert!(m <= 10f32.powf(-3.0 / 20.0) + 1e-6);
}

#[test]
fn param_change_has_no_click() {
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&Params::unity());
    let x = sine(1000.0, -50.0, 0.5, FS);
    let (a, _) = run_on(&h, &x, &x, 512);
    let mut p = Params::unity();
    p.left = [fit(30.0, 30.0, 1.0); 12];
    p.right = p.left;
    h.set_params(&p);
    let n = x.len();
    let x2: Vec<f32> = (n..2 * n)
        .map(|i| (10f64.powf(-50.0 / 20.0) * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / FS).sin()) as f32)
        .collect();
    let (b, _) = run_on(&h, &x2, &x2, 512);
    let mut y = a;
    y.extend(b);
    let mut worst = 0.0f32;
    for w in y.windows(2) {
        worst = worst.max((w[1] - w[0]).abs());
    }
    let limit = 1.2 * 2.0 * std::f32::consts::PI * 1000.0 / 48000.0 * 10f32.powf(-20.0 / 20.0);
    println!("param_change_has_no_click: max step {worst} limit {limit}");
    assert!(worst <= limit);
}

#[test]
fn nan_input_is_sanitized() {
    let mut p = Params::unity();
    p.left = [fit(20.0, 20.0, 2.0); 12];
    p.right = p.left;
    let x = sine(1000.0, -30.0, 0.5, FS);
    let (reference, _) = run(&p, &x, &x, 512);
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    let mut bad = x[..512].to_vec();
    for (i, v) in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY].iter().cycle().take(10).enumerate() {
        bad[100 + i] = *v;
    }
    let mut bad_r = bad.clone();
    unsafe { h.process(&mut bad, &mut bad_r) };
    assert!(bad.iter().chain(bad_r.iter()).all(|v| v.is_finite()));
    let (clean, _) = run_on(&h, &x, &x, 512);
    let a = level_dbfs(&clean, 0.25, FS);
    let b = level_dbfs(&reference, 0.25, FS);
    println!("nan_input_is_sanitized: {a:.3} vs ref {b:.3}");
    assert!((a - b).abs() <= 0.5);
}

#[test]
fn nan_speech_weight_is_finite_and_audible() {
    let mut p = Params::unity();
    p.speech_weight = f64::NAN;
    let x = sine(1000.0, -20.0, 1.0, FS);
    let (y, _) = run(&p, &x, &x, 512);
    assert!(y.iter().all(|v| v.is_finite()));
    let d = level_dbfs(&y, 0.3, FS);
    println!("nan_speech_weight_is_finite_and_audible: {d:.3} dBFS");
    assert!(d > -30.0);
}

#[test]
fn oversized_block_is_chunked() {
    let mut p = Params::unity();
    p.left = [fit(30.0, 15.0, 2.5); 12];
    p.right = p.left;
    let n = 3 * 512 + 7;
    let x = noise(0.1, n, 11);
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    let (a, _) = run_on(&h, &x, &x, n);
    let (b, _) = run(&p, &x, &x, 256);
    let d = a.iter().zip(&b).fold(0.0f32, |m, (u, v)| m.max((u - v).abs()));
    println!("oversized_block_is_chunked: max diff {d}");
    assert!(d <= 1e-6);
}

#[test]
fn silence_stays_silent() {
    let mut p = Params::unity();
    p.left = [fit(60.0, 25.0, 4.5); 12];
    p.right = p.left;
    let x = vec![0.0f32; (10.0 * FS) as usize];
    let (l, r) = run(&p, &x, &x, 512);
    let m = max_abs(&l).max(max_abs(&r));
    println!("silence_stays_silent: max {m}");
    assert!(m <= 1e-6);
}

#[test]
fn no_alloc_in_process() {
    let mut p = Params::unity();
    p.left = [fit(40.0, 20.0, 3.0); 12];
    p.right = p.left;
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    let mut l = noise(0.1, 512, 1);
    let mut r = noise(0.1, 512, 2);
    l[3] = f32::NAN;
    assert_no_alloc(|| {
        for _ in 0..10 {
            unsafe { h.process(&mut l, &mut r) };
        }
    });
}

#[test]
fn capture_does_not_allocate() {
    // Capture is always on; process must not allocate even while the spectrum is being read.
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&Params::unity());
    let mut l = noise(0.1, 512, 1);
    let mut r = noise(0.1, 512, 2);
    assert_no_alloc(|| {
        for _ in 0..20 {
            unsafe { h.process(&mut l, &mut r) };
        }
    });
    let s = h.spectrum();
    assert!(s.in_db[0].iter().any(|&v| v > -100.0), "capture should have data");
}

#[test]
fn meters_report_in_and_out() {
    let mut p = Params::unity();
    p.output_gain_db = -10.0;
    let x = sine(1000.0, -20.0, 2.0, FS);
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    run_on(&h, &x, &x, 512);
    let m = h.meters();
    println!("meters: in {:?} out {:?}", m.in_rms_db, m.out_rms_db);
    assert!((m.in_rms_db[0] + 20.0).abs() <= 0.5);
    assert!((m.out_rms_db[0] + 30.0).abs() <= 0.5);
}

#[test]
fn low_fs_strong_profile_is_finite_and_below_ceiling() {
    let fit_l = |g: f64, cr: f64| fit(g, g * 0.5, cr);
    for fs in [8_000.0, 16_000.0, 22_050.0] {
        let mut p = Params::unity();
        p.left = [
            fit_l(60.0, 4.0), fit_l(60.0, 4.0), fit_l(25.0, 3.0), fit_l(25.0, 3.0), fit_l(25.0, 3.0), fit_l(4.5, 2.0),
            fit_l(4.5, 2.0), fit_l(4.5, 2.0), fit_l(4.5, 2.0), fit_l(4.5, 2.0), fit_l(4.5, 2.0), fit_l(4.5, 2.0),
        ];
        p.right = p.left;
        let h = Handle::new(fs, 512).unwrap();
        h.set_params(&p);
        let mut x = noise(0.5, (fs * 2.0) as usize, 11);
        let s = sine(440.0, -6.0, 2.0, fs);
        for (a, b) in x.iter_mut().zip(&s) {
            *a = (*a + *b).clamp(-1.0, 1.0);
        }
        let (y, _) = run_on(&h, &x, &x, 512);
        let ceiling = 10f32.powf(-3.0 / 20.0) * 1.01;
        assert!(y.iter().all(|v| v.is_finite()), "fs={fs} nonfinite");
        assert!(max_abs(&y) <= ceiling, "fs={fs} max {} > ceiling {ceiling}", max_abs(&y));
        // must not be permanently silent afterwards: a quiet tone still comes out loud
        let tone = sine(440.0, -40.0, 1.0, fs);
        let (z, _) = run_on(&h, &tone, &tone, 512);
        assert!(z.iter().all(|v| v.is_finite()), "fs={fs} nonfinite after");
        assert!(level_dbfs(&z, 0.5, fs) > -45.0, "fs={fs} went silent: {}", level_dbfs(&z, 0.5, fs));
    }
}

#[test]
fn hf_bursts_do_not_pump_bass() {
    let fs = FS;
    let sig = pump_signal(fs, 10.0);
    // (strength, attack ms, release ms, max allowed bass modulation dB)
    for (s, atk, rel, max) in [(0.5, 5.0, 50.0, 3.0), (0.5, 10.0, 200.0, 3.0), (1.0, 5.0, 50.0, 4.5), (1.0, 10.0, 200.0, 4.5)] {
        let mut p = Params::unity();
        p.left = pump_fit(&PUMP_LEFT, s);
        p.right = pump_fit(&PUMP_RIGHT, s);
        set_timing(&mut p, atk);
        p.output_gain_db = 0.0;
        p.mpo_dbfs = -3.0;
        let (l, r) = run(&p, &sig, &sig, 512);
        let (ml, mr) = (mod_200_db(&l, fs), mod_200_db(&r, fs));
        println!("pump s={s} rel={rel}: L {ml:.1} dB R {mr:.1} dB");
        assert!(ml <= max && mr <= max, "s={s} rel={rel}: bass modulation L {ml:.1} dB, R {mr:.1} dB > {max}");
    }
}

#[test]
fn loud_tones_stay_clean_under_output_budget() {
    // Loud enough that the cross-band output budget engages; the cap must not ripple
    // with the waveform (that is audible as distortion).
    for f in [50.0, 100.0, 200.0, 1000.0] {
        let mut p = Params::unity();
        p.left = pump_fit(&PUMP_LEFT, 0.5);
        p.right = pump_fit(&PUMP_RIGHT, 0.5);
        let x = sine(f, -6.0, 6.0, FS);
        let (l, r) = run(&p, &x, &x, 512);
        // Last second only, after the headroom AGC has settled.
        let start = l.len() - FS as usize;
        let len = (((l.len() - start) as f64 * f / FS).floor() * FS / f).round() as usize;
        let (tl, tr) = (thd_n_db(&l[start..start + len], f, FS), thd_n_db(&r[start..start + len], f, FS));
        println!("thd {f} Hz: L {tl:.1} dB R {tr:.1} dB");
        assert!(tl <= -70.0 && tr <= -70.0, "{f} Hz: THD+N L {tl:.1} dB, R {tr:.1} dB");
    }
}

/// Energy (sum of Goertzel bin powers) of `x` from `lo` to `hi` Hz in 4 Hz steps.
fn band_energy(x: &[f32], lo: f64, hi: f64) -> f64 {
    let mut e = 0.0;
    let mut f = lo;
    while f <= hi {
        let c = 2.0 * (2.0 * std::f64::consts::PI * f / FS).cos();
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for v in x {
            let s0 = *v as f64 + c * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        e += s1 * s1 + s2 * s2 - c * s1 * s2;
        f += 4.0;
    }
    e
}

#[test]
fn dense_treble_bursts_stay_clean() {
    // 80-tone 5-8 kHz bursts (sibilant / distorted-guitar-like treble). The kernel must not
    // create much energy below the input band (products of fast gain changes or clipping).
    let n = (FS * 3.0) as usize;
    let tones: Vec<(f64, f64)> = (0..80).map(|i| (5003.0 + 37.0 * i as f64, i as f64 * 2.399)).collect();
    for peak_db in [-12.0, -6.0] {
        let norm = 10f64.powf(peak_db / 20.0) / (tones.len() as f64).sqrt() / 3.0;
        let sig: Vec<f32> = (0..n)
            .map(|k| {
                let t = k as f64 / FS;
                let ph = t % 0.25;
                let env = if ph < 0.005 { ph / 0.005 } else if ph < 0.075 { 1.0 } else if ph < 0.080 { (0.080 - ph) / 0.005 } else { 0.0 };
                let s: f64 = tones.iter().map(|(f, p)| (2.0 * std::f64::consts::PI * f * t + p).sin()).sum();
                (norm * env * s) as f32
            })
            .collect();
        for (atk, rel) in [(5.0, 50.0), (10.0, 200.0)] {
            let mut p = Params::unity();
            p.left = pump_fit(&PUMP_LEFT, 0.5);
            p.right = pump_fit(&PUMP_RIGHT, 0.5);
            set_timing(&mut p, atk);
            let (l, _) = run(&p, &sig, &sig, 512);
            let w = &l[n / 3..];
            let ratio = 10.0 * (band_energy(w, 200.0, 4000.0) / band_energy(w, 5000.0, 8000.0)).log10();
            println!("treble bursts {peak_db} dBFS rel {rel}: products {ratio:.1} dB");
            assert!(ratio <= -58.0, "{peak_db} dBFS, release {rel}: products {ratio:.1} dB");
        }
    }
}

#[test]
fn reported_latency_matches_signal_delay() {
    // A unity kernel should pass a click through delayed by exactly the reported latency
    // (the filterbank adds phase shift but no bulk delay), so hosts can compensate.
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&Params::unity());
    let mut x = vec![0f32; 4096];
    x[100] = 0.5;
    let (y, _) = run_on(&h, &x, &x, 512);
    let peak = y.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0;
    let lat = h.latency_frames() as usize;
    println!("latency {lat}, click peak at {}", peak - 100);
    assert!((peak as i64 - 100 - lat as i64).abs() <= 8, "peak at +{}, latency {lat}", peak - 100);
}

#[test]
fn limiter_off_passes_above_mpo_but_clamps_full_scale() {
    let mut p = Params::unity();
    p.left = [fit(20.0, 20.0, 1.0); 12];
    p.right = p.left;
    p.mpo_dbfs = -10.0;
    p.limiter_enabled = 0.0;
    // -12 dBFS + 20 dB = +8 dBFS wanted: above the MPO, clamped at full scale.
    let x = sine(1000.0, -12.0, 1.0, FS);
    let (l, _) = run(&p, &x, &x, 512);
    let m = max_abs(&l);
    println!("limiter off: max {m}");
    assert!(m > 10f32.powf(-10.0 / 20.0) * 1.5 && m <= 1.0, "max {m}");
    // A quieter tone passes linearly, well above the -10 dBFS MPO.
    let x = sine(1000.0, -26.0, 1.0, FS);
    let (l, _) = run(&p, &x, &x, 512);
    let lv = level_dbfs(&l, 0.3, FS);
    assert!((lv + 6.0).abs() <= 1.0, "level {lv}");
}

#[test]
fn limiter_toggle_keeps_latency() {
    let h = Handle::new(FS, 512).unwrap();
    let lat = h.latency_frames();
    let mut p = Params::unity();
    p.limiter_enabled = 0.0;
    h.set_params(&p);
    let mut x = vec![0f32; 4096];
    x[100] = 0.5;
    let (y, _) = run_on(&h, &x, &x, 512);
    let peak = y.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0;
    assert!((peak as i64 - 100 - lat as i64).abs() <= 8, "peak at +{}, latency {lat}", peak - 100);
}

#[test]
fn reduction_meter_reports_safety_stage() {
    let mut p = Params::unity();
    p.left = [fit(20.0, 20.0, 1.0); 12];
    p.right = [fit(0.0, 0.0, 1.0); 12];
    p.mpo_dbfs = -10.0;
    // Left: -12 dBFS + 20 dB wants +8 dBFS, ~18 dB above the -10 MPO. Right: -30 dBFS, untouched.
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    run_on(&h, &sine(1000.0, -12.0, 2.0, FS), &sine(1000.0, -30.0, 2.0, FS), 512);
    let m = h.meters();
    println!("reduction {:?}", m.reduction_db);
    assert!(m.reduction_db[0] > 15.0 && m.reduction_db[0] < 21.0, "left {}", m.reduction_db[0]);
    assert!(m.reduction_db[1] < 0.5, "right {}", m.reduction_db[1]);
    // Limiter off: nothing is reduced by the safety stage (only the 0 dBFS clamp remains).
    p.limiter_enabled = 0.0;
    h.set_params(&p);
    run_on(&h, &sine(1000.0, -12.0, 2.0, FS), &sine(1000.0, -30.0, 2.0, FS), 512);
    let m = h.meters();
    assert!(m.reduction_db[0] < 0.1 && m.reduction_db[1] < 0.1, "off {:?}", m.reduction_db);
}

#[test]
fn input_gain_applies_before_bands_and_in_meter() {
    let mut p = Params::unity();
    p.input_gain_db = -10.0;
    let x = sine(1000.0, -20.0, 2.0, FS);
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    let (l, _) = run_on(&h, &x, &x, 512);
    let m = h.meters();
    // The In meter follows the input level: it shows what the bands get.
    assert!((m.in_rms_db[0] + 30.0).abs() <= 0.5, "in {}", m.in_rms_db[0]);
    let lv = level_dbfs(&l, 0.5, FS);
    assert!((lv + 30.0).abs() <= 0.3, "out {lv}");
}

#[test]
fn input_gain_drives_compression_less() {
    // A compressing band (2:1 above -60): 10 dB less input gives ~5 dB less output.
    let mut p = Params::unity();
    p.left = [fit(20.0, 0.0, 2.0); 12];
    p.right = p.left;
    p.mpo_dbfs = -1.0;
    let x = sine(1000.0, -20.0, 2.0, FS);
    let (a, _) = run(&p, &x, &x, 512);
    p.input_gain_db = -10.0;
    let (b, _) = run(&p, &x, &x, 512);
    let d = level_dbfs(&a, 1.0, FS) - level_dbfs(&b, 1.0, FS);
    assert!(d > 3.5 && d < 7.0, "output drop {d} dB");
}

#[test]
fn auto_mode_reports_speech_value_and_stays_bounded() {
    let mut p = Params::unity();
    p.left = [fit(20.0, 5.0, 2.0); 12];
    p.right = p.left;
    p.auto_mode = 1.0;
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    // A steady tone is music-like (no dips): the speech value falls toward 0.
    let (l, _) = run_on(&h, &sine(1000.0, -20.0, 12.0, FS), &sine(1000.0, -20.0, 12.0, FS), 512);
    let m = h.meters();
    assert!(m.speech < 0.1, "speech {}", m.speech);
    assert!(l.iter().all(|v| v.is_finite()));
}

#[test]
fn inactive_passes_input_through_delayed() {
    let mut p = Params::unity();
    p.left = [fit(20.0, 20.0, 1.0); 12];
    p.right = p.left;
    p.active = 0.0;
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    let x = sine(1000.0, -20.0, 0.5, FS);
    let (l, r) = run_on(&h, &x, &x, 512);
    let lat = h.latency_frames() as usize;
    for i in lat..x.len() {
        assert!((l[i] - x[i - lat]).abs() < 1e-6 && (r[i] - x[i - lat]).abs() < 1e-6, "sample {i}");
    }
}

#[test]
fn activity_switch_is_a_smooth_crossfade() {
    // +20 dB when active, 0 dB when inactive: the switch must glide, not jump.
    let mut p = Params::unity();
    p.left = [fit(20.0, 20.0, 1.0); 12];
    p.right = p.left;
    p.mpo_dbfs = -1.0;
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    let x = sine(200.0, -30.0, 1.0, FS);
    let (a, _) = run_on(&h, &x, &x, 512);
    p.active = 0.0;
    h.set_params(&p);
    let (b, _) = run_on(&h, &x, &x, 512);
    let lat = h.latency_frames();
    assert_eq!(lat, Handle::new(FS, 512).unwrap().latency_frames());
    // Steady states: about -10 dBFS active, -30 dBFS inactive.
    assert!((level_dbfs(&a, 0.5, FS) + 10.0).abs() < 1.0, "active {}", level_dbfs(&a, 0.5, FS));
    assert!((level_dbfs(&b, 0.5, FS) + 30.0).abs() < 1.0, "inactive {}", level_dbfs(&b, 0.5, FS));
    // No click: the largest sample step across the switch stays near a 200 Hz sine's own.
    let joined: Vec<f32> = a.iter().chain(b.iter()).copied().collect();
    let max_step = joined.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max);
    let sine_step = 2.0 * std::f32::consts::PI * 200.0 / FS as f32 * 10f32.powf(-10.0 / 20.0);
    assert!(max_step < 1.2 * sine_step, "step {max_step} vs {sine_step}");
}

#[test]
fn identical_fittings_match_single_fitting() {
    // Above the expansion range, identical fittings must agree once settled.
    // Weight 1 must also ignore the music set.
    let x = sine(1000.0, -30.0, 2.0, FS);
    let mut base = Params::unity();
    base.left = [fit(30.0, 15.0, 2.5); 12];
    base.right = base.left;
    base.music_left = base.left;
    base.music_right = base.right;
    let tail = |y: &[f32]| y[y.len() - 9600..].to_vec();
    let mut outs = Vec::new();
    for w in [0.0, 0.5, 1.0] {
        let mut p = base;
        p.speech_weight = w;
        outs.push(tail(&run(&p, &x, &x, 512).0));
    }
    for o in &outs[1..] {
        let d = outs[0].iter().zip(o).fold(0f32, |m, (u, v)| m.max((u - v).abs()));
        println!("settled diff across weights: {d:e}");
        assert!(d < 1e-3, "settled output depends on the weight: {d}");
    }
    let mut p = base;
    p.speech_weight = 1.0;
    p.music_left = [fit(0.0, 0.0, 1.0); 12];
    p.music_right = p.music_left;
    let d = outs[2].iter().zip(tail(&run(&p, &x, &x, 512).0)).fold(0f32, |m, (u, v)| m.max((u - v).abs()));
    assert!(d < 1e-6, "weight 1 must ignore the music set: {d}");
}

#[test]
fn mode_switch_is_click_free() {
    let mut p = Params::unity();
    p.left = [fit(40.0, 20.0, 3.0); 12];
    p.right = p.left;
    p.music_left = [fit(10.0, 10.0, 1.0); 12];
    p.music_right = p.music_left;
    p.speech_weight = 0.0;
    let x = sine(1000.0, -20.0, 3.0, FS);
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    let half = x.len() / 2 / 512 * 512;
    let (mut l, mut r) = (x.clone(), x.clone());
    for (i, (a, b)) in l.chunks_mut(512).zip(r.chunks_mut(512)).enumerate() {
        if i * 512 == half {
            p.speech_weight = 1.0;
            h.set_params(&p);
        }
        unsafe { h.process(a, b) };
    }
    let steps = |s: &[f32]| s.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max);
    // Steady reference: the largest step of the signal after settling, before the switch.
    let steady = steps(&l[half / 2..half]).max(steps(&l[l.len() - 20_000..]));
    let around = steps(&l[half - 2048..half + 20_000]);
    assert!(around <= 2.0 * steady, "step {around} > 2 x steady {steady}");
}

/// Renders `x` on both channels with `p`, switches `active` to `to_active` after `switch_at`
/// frames and returns the output from the switch on (left, right).
fn render_switch(mut p: Params, x: &[f32], switch_at: usize, to_active: bool) -> (Handle, Vec<f32>, Vec<f32>) {
    let h = *Handle::new(FS, 512).unwrap();
    p.active = if to_active { 0.0 } else { 1.0 };
    h.set_params(&p);
    run_on(&h, &x[..switch_at], &x[..switch_at], 512);
    p.active = if to_active { 1.0 } else { 0.0 };
    h.set_params(&p);
    let (l, r) = run_on(&h, &x[switch_at..], &x[switch_at..], 512);
    (h, l, r)
}

#[test]
fn ceiling_holds_through_the_fade_to_inactive() {
    let mut p = Params::unity();
    p.mpo_dbfs = -20.0;
    let x = sine(1000.0, -1.0, 2.5, FS);
    let (h, l, r) = render_switch(p, &x, 24000, false);
    let c = 10f32.powf(-20.0 / 20.0);
    // Every sample mixed during the 50 ms fade leaves the limiter within the ceiling.
    let end = (0.050 * FS) as usize + h.latency_frames() as usize;
    assert!(max_abs(&l[..end]) <= c && max_abs(&r[..end]) <= c,
            "fade peak {:.2} dBFS", 20.0 * max_abs(&l[..end]).max(max_abs(&r[..end])).log10());
    // Once the fade is over the protection is released: the output is the delayed input again.
    let lat = h.latency_frames() as usize;
    let tail = l.len() - (0.2 * FS) as usize;
    for i in tail..l.len() {
        let want = x[24000 + i - lat];
        assert!((l[i] - want).abs() < 1e-4 && (r[i] - want).abs() < 1e-4, "sample {i}: {} vs {want}", l[i]);
    }
}

#[test]
fn ceiling_holds_through_the_fade_to_active() {
    let mut p = Params::unity();
    p.mpo_dbfs = -20.0;
    let x = sine(1000.0, -1.0, 1.0, FS);
    let (h, l, r) = render_switch(p, &x, 24000, true);
    let c = 10f32.powf(-20.0 / 20.0);
    // Samples still in the delay line at the switch were unprotected input; everything after is not.
    let lat = h.latency_frames() as usize;
    assert!(max_abs(&l[lat..]) <= c && max_abs(&r[lat..]) <= c,
            "peak after switch {:.2} dBFS", 20.0 * max_abs(&l[lat..]).max(max_abs(&r[lat..])).log10());
}

/// Parameter blocks that must be rejected whole: each breaks a safety-relevant value.
fn invalid_blocks(valid: &Params) -> Vec<(&'static str, Params)> {
    let mut out = Vec::new();
    let mut add = |name, f: &dyn Fn(&mut Params)| {
        let mut p = *valid;
        f(&mut p);
        out.push((name, p));
    };
    add("limiter NaN", &|p| p.limiter_enabled = f64::NAN);
    add("active NaN", &|p| p.active = f64::NAN);
    add("auto NaN", &|p| p.auto_mode = f64::NAN);
    add("mpo NaN", &|p| p.mpo_dbfs = f64::NAN);
    add("mpo +inf", &|p| p.mpo_dbfs = f64::INFINITY);
    add("mpo -inf", &|p| p.mpo_dbfs = f64::NEG_INFINITY);
    add("output +inf", &|p| p.output_gain_db = f64::INFINITY);
    add("output NaN", &|p| p.output_gain_db = f64::NAN);
    add("input +inf", &|p| p.input_gain_db = f64::INFINITY);
    add("speech weight +inf", &|p| p.speech_weight = f64::INFINITY);
    add("ratio 0", &|p| p.left[3].compression_ratio = 0.0);
    add("ratio -2", &|p| p.music_right[0].compression_ratio = -2.0);
    add("ratio NaN", &|p| p.right[5].compression_ratio = f64::NAN);
    add("soft gain inf", &|p| p.music_left[7].gain_soft_db = f64::INFINITY);
    add("loud gain NaN", &|p| p.right[11].gain_loud_db = f64::NAN);
    out
}

fn protected_params() -> Params {
    let mut p = Params::unity();
    p.mpo_dbfs = -20.0;
    p.left = [fit(20.0, 10.0, 2.0); 12];
    p.right = p.left;
    p.music_left = p.left;
    p.music_right = p.left;
    p
}

#[test]
fn an_invalid_block_keeps_the_last_valid_settings() {
    let valid = protected_params();
    let x = sine(1000.0, -1.0, 1.0, FS);
    let (ref_l, ref_r) = run(&valid, &x, &x, 512);
    for (name, bad) in invalid_blocks(&valid) {
        assert!(!bad.is_valid(), "{name} counts as valid");
        let h = Handle::new(FS, 512).unwrap();
        h.set_params(&valid);
        let (mut l, mut r) = run_on(&h, &x[..24064], &x[..24064], 512);
        h.set_params(&bad);
        let (l2, r2) = run_on(&h, &x[24064..], &x[24064..], 512);
        l.extend(l2);
        r.extend(r2);
        assert!(l == ref_l && r == ref_r, "{name}: output differs from the last valid settings");
    }
}

#[test]
fn a_documented_nan_speech_weight_is_still_valid() {
    let mut p = protected_params();
    p.speech_weight = f64::NAN;
    assert!(p.is_valid());
}

#[test]
fn an_invalid_first_block_keeps_the_defaults() {
    let x = sine(1000.0, -1.0, 0.5, FS);
    let (ref_l, _) = run(&Params::unity(), &x, &x, 512);
    let mut bad = Params::unity();
    bad.limiter_enabled = f64::NAN;
    let (l, _) = run(&bad, &x, &x, 512);
    assert!(l == ref_l, "an invalid first block replaced the defaults");
}

#[test]
fn bypass_impulse_arrives_after_the_reported_latency() {
    for fs in [44100.0, 48000.0, 96000.0] {
        let mut p = Params::unity();
        p.left = [fit(20.0, 20.0, 1.0); 12];
        p.right = p.left;
        let h = Handle::new(fs, 512).unwrap();
        h.set_params(&p);
        h.set_bypass(true);
        let n = (0.2 * fs) as usize;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        l[100] = 0.5;
        r[300] = -0.25;
        let (yl, yr) = run_on(&h, &l, &r, 512);
        let lat = h.latency_frames() as usize;
        for i in 0..n {
            let (wl, wr) = (if i == 100 + lat { 0.5 } else { 0.0 }, if i == 300 + lat { -0.25 } else { 0.0 });
            assert!(yl[i] == wl && yr[i] == wr, "{fs} Hz, sample {i}: {} {}", yl[i], yr[i]);
        }
    }
}

#[test]
fn starting_in_bypass_is_transparent_at_every_block_size() {
    let mut x = vec![0f32; 4096];
    x[10] = 0.85;
    let mut want = vec![0f32; 4096];
    want[410] = 0.85;
    for block in [64, 128, 256, 480, 512, 4096] {
        for bypass in [false, true] {
            let h = Handle::new(FS, 4096).unwrap();
            let mut p = Params::unity();
            p.mpo_dbfs = -20.0;
            p.active = if bypass { 1.0 } else { 0.0 };
            h.set_params(&p);
            h.set_bypass(bypass);
            for start in ["cold", "after reset"] {
                let (l, r) = run_on(&h, &x, &x, block);
                assert_eq!(l[410], 0.85, "block {block}, bypass {bypass}, {start}");
                assert!(l == want && r == want, "block {block}, bypass {bypass}, {start}: not the delayed input");
                unsafe { h.reset() };
            }
        }
    }
}

#[test]
fn turning_the_limiter_on_or_off_in_bypass_changes_nothing() {
    let h = Handle::new(FS, 512).unwrap();
    h.set_bypass(true);
    let mut p = Params::unity();
    p.mpo_dbfs = -20.0;
    let x = sine(1000.0, -1.0, 0.4, FS);
    let lat = h.latency_frames() as usize;
    let mut y = Vec::new();
    for (k, c) in x.chunks(500).enumerate() {
        p.limiter_enabled = (k / 3 % 2) as f64;
        h.set_params(&p);
        y.extend(run_on(&h, c, c, 500).0);
    }
    assert_eq!(y[lat..], x[..x.len() - lat]);
}

#[test]
fn bypass_toggles_glide_without_gaps_or_jumps() {
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&Params::unity());
    let x = sine(200.0, -20.0, 1.0, FS);
    let (mut l, mut r) = (x.clone(), x.clone());
    for (k, (a, b)) in l.chunks_mut(512).zip(r.chunks_mut(512)).enumerate() {
        h.set_bypass(k / 4 % 2 == 1);
        unsafe { h.process(a, b) };
    }
    let lat = h.latency_frames() as usize;
    let max_step = l[lat..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max);
    let sine_step = 2.0 * std::f32::consts::PI * 200.0 / FS as f32 * 10f32.powf(-20.0 / 20.0);
    assert!(max_step < 1.2 * sine_step, "step {max_step} vs {sine_step}");
    assert!(l[lat..].chunks(512).all(|c| c.iter().any(|v| *v != 0.0)), "an empty block");
}

/// Auto mode with clearly different speech and music fittings, over a signal whose
/// classification moves (music, then speech).
fn auto_render(blocks: &[usize]) -> (Vec<f32>, Vec<f32>) {
    let mut p = Params::unity();
    p.auto_mode = 1.0;
    p.left = [fit(30.0, 10.0, 3.0); 12];
    p.right = p.left;
    p.music_left = [fit(5.0, 5.0, 1.0); 12];
    p.music_right = p.music_left;
    let mut x = musiclike(5.0, FS);
    x.extend(speechlike(5.0, FS));
    let y: Vec<f32> = x.iter().map(|v| 0.7 * v).collect();
    let h = Handle::new(FS, 512).unwrap();
    h.set_params(&p);
    let (mut l, mut r) = (x, y);
    let (mut pos, mut k) = (0, 0);
    while pos < l.len() {
        let end = (pos + blocks[k % blocks.len()]).min(l.len());
        unsafe { h.process(&mut l[pos..end], &mut r[pos..end]) };
        pos = end;
        k += 1;
    }
    (l, r)
}

#[test]
fn auto_mode_output_does_not_depend_on_the_block_size() {
    let (rl, rr) = auto_render(&[512]);
    for blocks in [&[480][..], &[37, 511, 1, 1000, 129, 64][..]] {
        let (l, r) = auto_render(blocks);
        let first = (0..l.len()).find(|&i| l[i] != rl[i] || r[i] != rr[i]);
        assert!(first.is_none(), "blocks {blocks:?}: first difference at sample {}", first.unwrap());
    }
}

#[test]
fn silence_after_a_tone_never_outputs_subnormal_samples() {
    let mut p = Params::unity();
    p.left = [fit(30.0, 10.0, 3.0); 12];
    p.right = p.left;
    p.music_left = p.left;
    p.music_right = p.left;
    let mut x = sine(200.0, -6.0, 1.0, FS);
    x.extend(vec![0.0; (3.0 * FS) as usize]);
    let (l, r) = run(&p, &x, &x, 512);
    let sub = l.iter().chain(&r).filter(|v| v.is_subnormal()).count();
    assert_eq!(sub, 0, "{sub} subnormal output samples");
    let tail = &l[l.len() - 4800..];
    assert!(tail.iter().all(|&v| v == 0.0), "silence is not exactly zero: max {:e}, nonzero {}",
            tail.iter().fold(0f32, |m, v| m.max(v.abs())), tail.iter().filter(|v| **v != 0.0).count());
}

#[test]
fn short_tones_survive_silence_with_fixed_or_compressed_gain() {
    for (band, min_gain) in [(BandFitting::UNITY, -0.1), (fit(12.0, 5.0, 60.0 / 53.0), 7.0)] {
        let mut p = Params::unity();
        p.left = [band; 12];
        let mut x = vec![0.0; 48000];
        x.extend(sine(1000.0, -40.0, 0.010, FS));
        x.resize(52800, 0.0);
        let y = run(&p, &x, &x, 137).0;
        let gain = level_dbfs(&y, 0.0, FS) - level_dbfs(&x, 0.0, FS);
        assert!(gain >= min_gain && gain <= band.gain_soft_db + 0.1, "burst gain {gain}");
    }
}

#[test]
fn fixed_eq_keeps_quiet_details_and_music_preserves_decays() {
    for (band, weight) in [(fit(6.0, 6.0, 1.0), 1.0), (fit(6.0, 2.0, 60.0 / 56.0), 0.0)] {
        let mut p = Params::unity();
        p.left = [band; 12];
        p.music_left = p.left;
        p.speech_weight = weight;
        let x = sine(1000.0, -90.0, 0.3, FS);
        let y = run(&p, &x, &x, 512).0;
        let gain = level_dbfs(&y, 0.2, FS) + 90.0;
        assert!((gain - 6.0).abs() < 0.1, "weight {weight}, gain {gain}");
    }
}

#[test]
fn bypass_preserves_tones_near_phase_opposition() {
    for freq in [1000.0, 1711.0, 3920.0, 6050.0] {
        let x = sine(freq, -20.0, 0.4, FS);
        for active in [true, false] {
            let (h, y, _) = render_switch(Params::unity(), &x, 9600, active);
            let start = h.latency_frames() as usize - 144;
            for window in y[start..start + 2400].chunks_exact(96) {
                let db = level_dbfs(window, 0.0, FS);
                assert!((-22.0..-18.0).contains(&db), "{freq} Hz, active {active}, {db} dB");
            }
        }
    }
}

#[test]
fn bypass_keeps_the_tone_when_processed_gain_is_higher() {
    let mut p = Params::unity();
    p.left = [fit(12.0, 12.0, 1.0); 12];
    p.right = p.left;
    let x = sine(3920.0, -40.0, 0.4, FS);
    let (h, y, _) = render_switch(p, &x, 9600, false);
    let start = h.latency_frames() as usize - 144;
    for window in y[start..start + 2400].chunks_exact(96) {
        let db = level_dbfs(window, 0.0, FS);
        assert!((-42.0..-26.0).contains(&db), "dip or overshoot: {db} dB");
    }
}

#[test]
fn only_music_partially_links_limiting_of_asymmetric_peaks() {
    let l = noise(0.9, 24000, 73);
    let r = sine(1000.0, -40.0, 0.5, FS);
    let render = |weight| {
        let mut p = Params::unity();
        p.speech_weight = weight;
        p.mpo_dbfs = -12.0;
        let (left, right) = run(&p, &l, &r, 128);
        assert!(max_abs(&left) <= 10f32.powf(-12.0 / 20.0));
        level_dbfs(&right, 0.1, FS)
    };
    let (speech, blend, music) = (render(1.0), render(0.5), render(0.0));
    assert!((speech + 40.0).abs() < 0.01);
    assert!(music < blend && blend < speech && music > -42.6, "{music} {blend} {speech}");
}

#[test]
fn bypass_retains_bass_during_the_fade() {
    let x = sine(80.0, -20.0, 0.4, FS);
    let (h, y, _) = render_switch(Params::unity(), &x, 9600, false);
    let start = h.latency_frames() as usize - 144;
    for window in y[start..start + 2400].windows(600).step_by(150) {
        let db = level_dbfs(window, 0.0, FS);
        assert!((-23.0..-17.0).contains(&db), "80 Hz dip or overshoot: {db} dB");
    }
}
