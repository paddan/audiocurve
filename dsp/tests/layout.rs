use audiocurve_dsp::*;
#[test] fn params_is_1208_bytes() { assert_eq!(std::mem::size_of::<Params>(), 1208); }
#[test] fn meters_is_44_bytes() { assert_eq!(std::mem::size_of::<Meters>(), 44); }
#[test] fn centers_and_crossovers() {
    assert_eq!(CENTERS, [125.,250.,500.,750.,1000.,1500.,2000.,3000.,4000.,6000.,8000.,12000.]);
    let x = crossovers(); assert!((x[0]-176.777).abs() < 0.01 && (x[10]-9797.959).abs() < 0.01);
}
#[test] fn gain_curve() {
    let b = BandFitting { gain_soft_db: 60., gain_loud_db: 25., compression_ratio: 4.5 };
    let mild = BandFitting { gain_soft_db: 12., gain_loud_db: 5., compression_ratio: 1.2 };
    assert_eq!(gain_db(&BandFitting::UNITY, -120.), 0.);
    assert_eq!(gain_db(&mild, -120.), 8.);
    assert_eq!(gain_db(&b, -120.), 42.);
    assert_eq!(gain_db(&b, -90.), 45.); assert_eq!(gain_db(&b, -70.), 60.);
    assert_eq!(gain_db(&b, -60.), 60.); assert!((gain_db(&b, -15.) - 25.).abs() < 1e-9);
}
#[test] fn gain_never_falls_below_the_loud_gain() {
    // Steep: the curve reaches the loud gain at about -36 dBFS and stays there.
    let b = BandFitting { gain_soft_db: 24., gain_loud_db: 9., compression_ratio: 2.7 };
    assert_eq!(gain_db(&b, -60.), 24.);
    assert!((gain_db(&b, -45.) - (24. - 15. * (1. - 1. / 2.7))).abs() < 1e-9);
    for l in [-30., -20., -10., 0., 12.] { assert_eq!(gain_db(&b, l), 9., "{l}"); }
    // A loud gain above the soft one is no floor: the gain never rises with the level.
    let up = BandFitting { gain_soft_db: 5., gain_loud_db: 12., compression_ratio: 1. };
    for l in [-60., -30., 0.] { assert_eq!(gain_db(&up, l), 5.); }
}
#[test] fn prescribed_curves_are_unchanged_up_to_full_scale() {
    // Ratio = 60 / (60 - (soft - loud)), as prescribed: the floor is first met at 0 dBFS.
    for (soft, loud) in [(24., 9.), (48., 20.), (3., 3.), (54., 22.5)] {
        let b = BandFitting { gain_soft_db: soft, gain_loud_db: loud, compression_ratio: 60. / (60. - (soft - loud)) };
        for i in 0..=60 {
            let l = -60. + i as f64;
            let plain = soft + (l + 60.) * (1. / b.compression_ratio - 1.);
            assert!((gain_db(&b, l) - plain).abs() < 1e-9, "{soft}/{loud} at {l}");
        }
    }
}
#[test] fn spectrum_layout() {
    assert_eq!(std::mem::size_of::<Spectrum>(), 1920);
    assert_eq!(std::mem::offset_of!(Spectrum, freq_hz), 0);
    assert_eq!(std::mem::offset_of!(Spectrum, in_db), 384);
    assert_eq!(std::mem::offset_of!(Spectrum, out_db), 1152);
    assert_eq!(SPECTRUM_POINTS, 96);
}
