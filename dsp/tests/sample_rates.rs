//! Ceiling, latency and distortion at every supported host rate, not only 48 kHz.
mod support;
#[path = "support/measure/mod.rs"]
mod measure;
use audiocurve_dsp::*;
use measure::metrics::true_peak;
use support::*;

const RATES: [f64; 4] = [44100.0, 48000.0, 96000.0, 192000.0];
/// THD+N gate below the band budget (dB).
const THD_N_LIMIT_DB: f64 = -110.0;

fn fit(s: f64, l: f64, cr: f64) -> BandFitting {
    BandFitting { gain_soft_db: s, gain_loud_db: l, compression_ratio: cr }
}

fn with_fitting(b: BandFitting) -> Params {
    let mut p = Params::unity();
    p.left = [b; 12];
    p.right = p.left;
    p.music_left = p.left;
    p.music_right = p.left;
    p
}

fn render(fs: f64, p: &Params, x: &[f32]) -> (Handle, Vec<f32>, Vec<f32>) {
    let h = *Handle::new(fs, 512).unwrap();
    h.set_params(p);
    let (mut l, mut r) = (x.to_vec(), x.to_vec());
    for (a, b) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
        unsafe { h.process(a, b) };
    }
    (h, l, r)
}

/// The kernel's band lookahead (3 ms), the part of its latency before the crossfade.
fn band_lookahead(fs: f64) -> usize {
    ((0.003 * fs).round() as usize).max(1)
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

#[test]
fn ceiling_holds_for_sample_and_true_peaks_at_every_rate() {
    for fs in RATES {
        let mut p = with_fitting(fit(60.0, 25.0, 4.5));
        p.mpo_dbfs = -3.0;
        let x = noise(10f32.powf(-6.0 / 20.0), (2.0 * fs) as usize, 5);
        let (_, l, r) = render(fs, &p, &x);
        let c = 10f32.powf(-3.0 / 20.0);
        let tp = 20.0 * true_peak(&l).max(true_peak(&r)).log10();
        println!("{fs} Hz: sample peak {:.2} dBFS, true peak {tp:.2} dBFS", 20.0 * peak(&l).max(peak(&r)).log10());
        assert!(peak(&l) <= c && peak(&r) <= c, "{fs} Hz: sample peak over the ceiling");
        assert!(tp <= -3.0, "{fs} Hz: true peak {tp:.2} dBFS over -3");
    }
}

#[test]
fn reported_latency_matches_the_click_delay_at_every_rate() {
    for fs in RATES {
        let h = Handle::new(fs, 512).unwrap();
        h.set_params(&Params::unity());
        let n = (0.1 * fs) as usize;
        let mut x = vec![0f32; n];
        x[100] = 0.5;
        let (mut l, mut r) = (x.clone(), x.clone());
        for (a, b) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            unsafe { h.process(a, b) };
        }
        let at = l.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0 - 100;
        let lat = h.latency_frames() as usize;
        // Phase shift of the filterbank, no bulk delay: the click peaks within 8 samples.
        println!("{fs} Hz: latency {lat} ({:.2} ms), click at +{at}", lat as f64 / fs * 1000.0);
        assert!((at as i64 - lat as i64).abs() <= 8, "{fs} Hz: click at +{at}, latency {lat}");
        h.set_bypass(true);
        let (mut bl, mut br) = (vec![0f32; n * 4], vec![0f32; n * 4]);
        for (a, b) in bl.chunks_mut(512).zip(br.chunks_mut(512)) {
            unsafe { h.process(a, b) };
        }
        let (mut il, mut ir) = (vec![0f32; n], vec![0f32; n]);
        il[100] = 0.5;
        for (a, b) in il.chunks_mut(512).zip(ir.chunks_mut(512)) {
            unsafe { h.process(a, b) };
        }
        assert_eq!(il[100 + lat], 0.5, "{fs} Hz: bypass delay is not the reported latency");
    }
}

#[test]
fn ceiling_holds_through_both_fades_at_every_rate() {
    for fs in RATES {
        let mut p = Params::unity();
        p.mpo_dbfs = -20.0;
        let c = 10f32.powf(-20.0 / 20.0);
        for to_active in [false, true] {
            let x = sine(1000.0, -1.0, 0.6, fs);
            let h = Handle::new(fs, 512).unwrap();
            let split = (0.4 * fs) as usize / 512 * 512;
            p.active = if to_active { 0.0 } else { 1.0 };
            h.set_params(&p);
            let (mut a, mut b) = (x[..split].to_vec(), x[..split].to_vec());
            for (u, v) in a.chunks_mut(512).zip(b.chunks_mut(512)) { unsafe { h.process(u, v) }; }
            p.active = if to_active { 1.0 } else { 0.0 };
            h.set_params(&p);
            let (mut l, mut r) = (x[split..].to_vec(), x[split..].to_vec());
            for (u, v) in l.chunks_mut(512).zip(r.chunks_mut(512)) { unsafe { h.process(u, v) }; }
            let lat = h.latency_frames() as usize;
            // The mix happens after the 3 ms band lookahead and before the limiter, so a
            // sample mixed during the fade leaves within the limiter's latency.
            let lim_lat = lat - band_lookahead(fs);
            let fade = (0.050 * fs) as usize;
            let window = if to_active { lat..l.len() } else { 0..fade + lim_lat };
            assert!(peak(&l[window.clone()]) <= c && peak(&r[window]) <= c,
                    "{fs} Hz, to {}: over the ceiling", if to_active { "active" } else { "inactive" });
        }
    }
}

/// Everything taken in during the fade leaves under the ceiling, wherever the fade ends in a
/// block: the last sample with a processed share, and the last one of the 50 ms.
#[test]
fn the_ceiling_holds_to_the_last_mixed_sample() {
    let check = |fs: f64| {
        let ms = |t: f64| (t * fs / 1000.0).round() as usize;
        let fade = ms(50.0);
        for block in [128, 240, 480, 512, 600, 800, ms(10.0)] {
            for (at, bypass) in [(fade - 2 - ms(3.0), false), (fade - 2 - ms(3.0), true), (fade - 1, false)] {
                let h = Handle::new(fs, 2048).unwrap();
                let mut p = Params::unity();
                p.mpo_dbfs = -20.0;
                h.set_params(&p);
                let mut x = vec![0f32; block + at + 1 + h.latency_frames() as usize];
                x[block + at] = 0.95;
                let mut r = x.clone();
                for (k, (a, b)) in x.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
                    if k == 1 {
                        p.active = if bypass { 1.0 } else { 0.0 };
                        h.set_params(&p);
                        h.set_bypass(bypass);
                    }
                    unsafe { h.process(a, b) };
                }
                let out = peak(&x).max(peak(&r));
                assert!(out <= 0.1, "{fs} Hz, block {block}, frame {at}, bypass {bypass}: {out}");
            }
        }
    };
    std::thread::scope(|s| {
        for fs in [44100.0, 48000.0, 88200.0, 96000.0, 192000.0] {
            s.spawn(move || check(fs));
        }
    });
}

#[test]
fn distortion_and_noise_stay_low_at_every_rate() {
    for fs in RATES {
        for (name, b) in [("unity", fit(0.0, 0.0, 1.0)), ("mild", fit(20.0, -10.0, 2.0))] {
            let p = with_fitting(b);
            let line = |f: f64, level: f64| {
                // A whole number of cycles over 1 s, measured after 0.5 s of settling.
                let x = sine(f, level, 1.5, fs);
                let (_, l, _) = render(fs, &p, &x);
                thd_n_db(&l[(0.5 * fs) as usize..], f, fs)
            };
            let (lo, mid, hi, quiet) = (line(100.0, -20.0), line(1000.0, -20.0), line(6000.0, -20.0), line(1000.0, -60.0));
            println!("{fs} Hz {name}: THD+N at -20 dBFS: 100 Hz {lo:.1}, 1 kHz {mid:.1}, 6 kHz {hi:.1}; 1 kHz at -60 dBFS {quiet:.1} dB");
            // Interim gate until absolute limits are decided (plan section 8). With f32 filter
            // state the 100 Hz tone reached -80 dB at 192 kHz.
            for (what, v) in [("100 Hz", lo), ("1 kHz", mid), ("6 kHz", hi), ("1 kHz at -60 dBFS", quiet)] {
                assert!(v <= THD_N_LIMIT_DB, "{fs} Hz {name}, {what}: THD+N {v:.1} dB over {THD_N_LIMIT_DB} dB");
            }
        }
    }
}

#[test]
fn the_fade_lasts_exactly_50_ms_at_every_rate() {
    for fs in RATES {
        // Limiter off: the output is the mix, delayed, with no gain of its own.
        let mut p = with_fitting(fit(20.0, 20.0, 1.0));
        p.limiter_enabled = 0.0;
        let x = sine(1000.0, -40.0, 0.5, fs);
        let h = Handle::new(fs, 512).unwrap();
        h.set_params(&p);
        let (mut a, mut b) = (x.clone(), x.clone());
        for (u, v) in a.chunks_mut(512).zip(b.chunks_mut(512)) { unsafe { h.process(u, v) }; }
        p.active = 0.0;
        h.set_params(&p);
        let (mut l, mut r) = (x.clone(), x.clone());
        for (u, v) in l.chunks_mut(512).zip(r.chunks_mut(512)) { unsafe { h.process(u, v) }; }
        let lat = h.latency_frames() as usize;
        let lim_lat = lat - band_lookahead(fs);
        let fade = (0.050 * fs).round() as usize;
        // The gain steps once per sample from the first sample after the switch, so sample
        // fade - 2 is the last with any processed share and sample fade - 1 is dry.
        let dry = |i: usize| x[(i + x.len() - lat) % x.len()];
        let last_mixed = fade - 2 + lim_lat;
        assert!((l[last_mixed] - dry(last_mixed)).abs() > 1e-6, "{fs} Hz: the fade ended early");
        assert!((l[last_mixed + 1..]).iter().enumerate().all(|(k, v)| *v == dry(last_mixed + 1 + k)),
                "{fs} Hz: not dry after the fade");
    }
}
