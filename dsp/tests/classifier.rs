mod support;
use audiocurve_dsp::classifier::Classifier;
use support::{musiclike, speechlike};

const FS: f64 = 48000.0;

fn run(c: &mut Classifier, x: &[f32]) {
    for ch in x.chunks(512) { c.process(ch, ch); }
}

#[test]
fn speechlike_is_detected() {
    let mut c = Classifier::new(FS);
    run(&mut c, &speechlike(20.0, FS));
    assert!(c.speech() > 0.9, "speech {}", c.speech());
}

#[test]
fn musiclike_is_music() {
    let mut c = Classifier::new(FS);
    run(&mut c, &musiclike(20.0, FS));
    assert!(c.speech() < 0.1, "speech {}", c.speech());
}

#[test]
fn switches_back_and_forth_smoothly() {
    let mut c = Classifier::new(FS);
    run(&mut c, &musiclike(15.0, FS));
    let mut prev = c.speech();
    let mut max_step = 0f32;
    for ch in speechlike(25.0, FS).chunks(512) {
        c.process(ch, ch);
        max_step = max_step.max((c.speech() - prev).abs());
        prev = c.speech();
    }
    assert!(c.speech() > 0.9, "after speech {}", c.speech());
    assert!(max_step < 0.02, "step {max_step}"); // 1.5 s glide: ~1 % per 10 ms block
    run(&mut c, &musiclike(25.0, FS));
    assert!(c.speech() < 0.1, "after music {}", c.speech());
}

#[test]
fn track_gap_and_silence_keep_the_decision() {
    let mut c = Classifier::new(FS);
    run(&mut c, &musiclike(15.0, FS));
    run(&mut c, &vec![0f32; (5.0 * FS) as usize]);
    assert!(c.speech() < 0.1, "during gap {}", c.speech());
    // The next track's first seconds (gap edge) must not flip it to speech.
    let mut peak = 0f32;
    for ch in musiclike(10.0, FS).chunks(512) { c.process(ch, ch); peak = peak.max(c.speech()); }
    assert!(peak < 0.1, "peak after gap {peak}");
}

#[test]
fn non_finite_input_is_harmless() {
    let mut c = Classifier::new(FS);
    let x = vec![f32::NAN; 48000];
    run(&mut c, &x);
    assert!(c.speech().is_finite());
}

#[test]
fn inverted_polarity_in_one_channel_classifies_the_same() {
    let x = speechlike(12.0, FS);
    let inv: Vec<f32> = x.iter().map(|v| -v).collect();
    let (mut a, mut b) = (Classifier::new(FS), Classifier::new(FS));
    for (cx, ci) in x.chunks(512).zip(inv.chunks(512)) {
        a.process(cx, cx);
        b.process(cx, ci);
        assert_eq!(a.speech(), b.speech());
    }
    assert!(a.speech() > 0.7, "speech {}", a.speech());
}
