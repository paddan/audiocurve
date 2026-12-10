use std::collections::BTreeMap;
use std::sync::OnceLock;

#[path = "support/measure/mod.rs"]
mod measure;

fn now() -> &'static BTreeMap<String, f64> {
    static NOW: OnceLock<BTreeMap<String, f64>> = OnceLock::new();
    NOW.get_or_init(|| measure::run_all(None))
}

#[test]
fn no_metric_worse_than_2_0_0() {
    let base: BTreeMap<String, f64> =
        serde_json::from_str(include_str!("../measurements/baseline-2.0.0.json")).unwrap();
    let now = now();
    for (k, b) in &base {
        let name = k.split('/').last().unwrap();
        if measure::report::REPORT_ONLY.contains(&name) {
            continue;
        }
        if !measure::report::LOWER_IS_BETTER.iter().any(|s| k.split('/').last().unwrap().starts_with(s)) {
            continue;
        }
        // Distortion below -100 dB is inaudible, below the 16-bit noise floor (~-96 dB): count it as equal.
        let (b, v) = if name.starts_with("thdn_") || name.starts_with("imd_") {
            (b.max(-100.0), now[k].max(-100.0))
        } else {
            (*b, now[k])
        };
        let tol = if k.contains("safety_active_pct") { 1.0 } else { 0.5 };
        assert!(v <= b + tol, "{k}: {v} > baseline {b}");
    }
}

#[test]
fn gain_modulation_at_most_half_of_2_0_0() {
    let base: BTreeMap<String, f64> =
        serde_json::from_str(include_str!("../measurements/baseline-2.0.0.json")).unwrap();
    let now = now();
    let mut checked = 0;
    for (k, b) in base.iter().filter(|(k, _)| k.ends_with("/gainmod_hf")) {
        assert!(now[k] <= 0.5 * b, "{k}: {} > 0.5 x baseline {b}", now[k]);
        checked += 1;
    }
    assert_eq!(checked, 4);
}

#[test]
fn no_inter_sample_peak_over_ceiling() {
    // Spec 1: no 4x-oversampled inter-sample peak exceeds the MPO ceiling.
    let isp: Vec<_> = now().iter().filter(|(k, _)| k.ends_with("/isp_over_db")).collect();
    assert_eq!(isp.len(), 4);
    for (k, v) in isp {
        assert!(*v <= 0.0, "{k}: {v} dB over the ceiling");
    }
}

#[test]
fn metrics_are_finite_and_complete() {
    let now = now();
    // Per audiogram: speech and music each have 9 thdn + 4 imd + 1 gainmod + 1 burst hold + 1
    // sibilant rise + 4 safety (incl. output gain) + 1 isp + 2 tilt; auto has the 4 safety keys only.
    assert_eq!(now.len(), 2 * (2 * (9 + 4 + 1 + 1 + 1 + 4 + 1 + 2) + 4));
    assert!(now.values().all(|v| v.is_finite()));
}

#[test]
fn opening_after_silence_does_not_apply_full_soft_gain_to_loud_attacks() {
    use audiocurve_dsp::Handle;
    use measure::{params, Mode, MILD};
    let fs = 48000.0;
    for mode in [Mode::Speech, Mode::Music] {
        let h = Handle::new(fs, 512).unwrap();
        h.set_params(&params(&MILD, mode));
        let mut l = vec![0.0; 48000];
        l.extend(measure::support::sine(1000.0, -20.0, 0.5, fs));
        let mut r = l.clone();
        unsafe { h.process(&mut l, &mut r) };
        let start = 48000 + h.latency_frames() as usize;
        let peak = |x: &[f32]| 20.0 * x.iter().map(|v| v.abs()).fold(0.0f32, f32::max).log10();
        let delta = peak(&l[start..start + 1440]) - peak(&l[68000..]);
        assert!(delta.abs() < 1.5, "{} onset relative to sustained level: {delta} dB", mode.name());
    }
}
