//! "Soften S" and the per-band compression adjustment.

mod support;

use audiocurve_core::editing;
use audiocurve_core::fitting::{self, CompressionMode, ParamsInput, Prescription};
use audiocurve_core::outputs::LevelSettings;
use audiocurve_core::profile::{Audiogram, AudiogramPoint, Ear, HearingProfile, ProfileValidationError};
use audiocurve_core::{BAND_COUNT, CENTERS};
use support::example_profile;

fn uniform(hl: f64) -> HearingProfile {
    let a = Audiogram {
        points: Audiogram::STANDARD_FREQUENCIES
            .iter()
            .map(|&f| AudiogramPoint { frequency_hz: f, threshold_db_hl: hl })
            .collect(),
    };
    let mut p = HearingProfile::flat();
    p.left = a.clone();
    p.right = a;
    p
}

#[test]
fn compression_cases_match_fixture() {
    let rows: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../Packages/AudioCurveCore/Tests/AudioCurveCoreTests/Fixtures/compression-cases.json"
    ))
    .unwrap();
    assert!(rows.len() >= 10);
    for r in &rows {
        let n = |k: &str| r[k].as_f64().unwrap();
        let i = CENTERS.iter().position(|&c| c == n("f")).unwrap();
        let mut p = uniform(n("hl"));
        editing::set_compression(&mut p, Ear::Left, i, n("adjust"));
        let b = fitting::bands_softened(&p, Ear::Left, 1.0, 0.0, n("softenS") / 100.0, Prescription::Speech)[i];
        assert!((b.gain_soft_db - n("soft")).abs() < 1e-3, "soft {r}: {b:?}");
        assert!((b.gain_loud_db - n("loud")).abs() < 1e-3, "loud {r}: {b:?}");
        assert!((b.compression_ratio - n("cr")).abs() < 1e-3, "cr {r}: {b:?}");
        assert!((fitting::gain_db(&b, -45.0) - n("gain45")).abs() < 1e-3, "gain45 {r}: {b:?}");
        assert!((fitting::gain_db(&b, -20.0) - n("gain20")).abs() < 1e-3, "gain20 {r}: {b:?}");
    }
}

#[test]
fn zero_is_exactly_the_plain_prescription() {
    for rx in [Prescription::Speech, Prescription::Music] {
        for ear in Ear::ALL {
            for s in [0.0, 0.5, 1.0] {
                let p = example_profile();
                assert_eq!(fitting::bands_softened(&p, ear, s, 0.3, 0.0, rx), fitting::bands(&p, ear, s, 0.3, rx));
            }
        }
    }
}

#[test]
fn music_is_never_affected() {
    let plain = fitting::bands(&example_profile(), Ear::Left, 1.0, 0.0, Prescription::Music);
    let mut p = example_profile();
    for b in 0..BAND_COUNT {
        editing::set_compression(&mut p, Ear::Left, b, 100.0);
    }
    assert_eq!(fitting::bands_softened(&p, Ear::Left, 1.0, 0.0, 1.0, Prescription::Music), plain);
}

#[test]
fn softening_only_lowers_gain_and_never_below_the_loud_gain() {
    let p = example_profile();
    for ear in Ear::ALL {
        let base = fitting::bands(&p, ear, 0.5, 0.3, Prescription::Speech);
        for s in [0.1, 0.5, 1.0] {
            let soft = fitting::bands_softened(&p, ear, 0.5, 0.3, s, Prescription::Speech);
            for i in 0..BAND_COUNT {
                for l in -90..=0 {
                    let (b, g) = (fitting::gain_db(&base[i], f64::from(l)), fitting::gain_db(&soft[i], f64::from(l)));
                    assert!(g <= b + 1e-9, "band {i} at {l}: {g} > {b}");
                    if l >= -60 {
                        assert!(g >= base[i].gain_loud_db.min(base[i].gain_soft_db) - 1e-9, "band {i} at {l}: {g}");
                    } else {
                        assert_eq!(g, b, "soft sounds keep their gain");
                    }
                    if CENTERS[i] < 4000.0 {
                        assert_eq!(g, b, "band {i} is outside the S bands");
                    }
                }
            }
        }
    }
}

#[test]
fn params_pass_soften_s_to_speech_only() {
    let p = example_profile();
    let mut input = ParamsInput::new(Some(&p), 0.5, -3.0, 0.0, CompressionMode::Auto);
    let plain = fitting::params(&input);
    input.soften_s = 0.75;
    let soft = fitting::params(&input);
    assert_eq!(soft.left, fitting::bands_softened(&p, Ear::Left, 0.5, 0.0, 0.75, Prescription::Speech));
    assert_eq!(soft.right, fitting::bands_softened(&p, Ear::Right, 0.5, 0.0, 0.75, Prescription::Speech));
    assert_ne!(soft.left, plain.left);
    assert_eq!((soft.music_left, soft.music_right), (plain.music_left, plain.music_right));
    // Without compression every band has a fixed gain, so there is nothing to soften.
    input.compression = false;
    let off = fitting::params(&input);
    input.soften_s = 0.0;
    assert_eq!(off, fitting::params(&input));
    // A bad value counts as 0.
    input.compression = true;
    input.soften_s = f64::NAN;
    assert_eq!(fitting::params(&input), plain);
}

#[test]
fn editing_sets_nudges_and_resets_one_band() {
    let mut p = HearingProfile::flat();
    editing::set_compression(&mut p, Ear::Right, 9, 130.0);
    assert_eq!(p.compression(Ear::Right)[9], 100.0);
    editing::set_compression(&mut p, Ear::Right, 9, -130.0);
    assert_eq!(p.compression(Ear::Right)[9], -100.0);
    editing::set_compression(&mut p, Ear::Right, 9, f64::NAN);
    assert_eq!(p.compression(Ear::Right)[9], -100.0, "NaN is ignored");
    assert!(p.compression(Ear::Left).iter().all(|&v| v == 0.0));
    editing::set_compression(&mut p, Ear::Right, 12, 10.0); // no such band
    editing::set_compression(&mut p, Ear::Right, 9, 0.0);
    assert_eq!(p, HearingProfile::flat());
}

#[test]
fn validation_checks_count_and_range() {
    let mut p = HearingProfile::flat();
    p.left_compression[3] = 100.5;
    assert_eq!(p.validate(), Err(ProfileValidationError::CompressionOutOfRange { ear: Ear::Left, band: 3 }));
    p.left_compression[3] = f64::NAN;
    assert!(p.validate().is_err());
    let mut q = HearingProfile::flat();
    q.right_compression.pop();
    assert_eq!(q.validate(), Err(ProfileValidationError::WrongCompressionCount(Ear::Right)));
}

#[test]
fn old_profiles_read_as_zero_and_unused_fields_are_not_written() {
    let p = example_profile();
    let json = serde_json::to_value(&p).unwrap();
    assert!(json.get("left_compression").is_none() && json.get("right_compression").is_none(), "{json}");
    let back: HearingProfile = serde_json::from_value(json).unwrap();
    assert_eq!(back, p);
    assert_eq!(back.validate(), Ok(()));

    let mut q = p.clone();
    editing::set_compression(&mut q, Ear::Left, 9, 40.0);
    let json = serde_json::to_value(&q).unwrap();
    assert_eq!(json["left_compression"][9], 40.0);
    assert_eq!(serde_json::from_value::<HearingProfile>(json).unwrap(), q);
}

#[test]
fn old_level_settings_read_as_zero() {
    let l: LevelSettings = serde_json::from_str(
        r#"{"strength":50.0,"input_gain_db":0.0,"output_gain_db":-5.0,"tone":30.0,"mpo_dbfs":-3.0}"#,
    )
    .unwrap();
    assert_eq!(l.soften_s, 0.0);
}
