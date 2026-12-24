use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use audiocurve_app::i18n::{self, Lang, formatted_date, formatted_date_time, tr, trf};
use audiocurve_app::model::app::{AppModel, Launch};
use audiocurve_app::model::hearing::Phase;
use audiocurve_app::model::wording::{Text, source};
use audiocurve_app::platform::fake::{FakeControl, fake};
use audiocurve_app::platform::{PlatformEvent, Wording};
use audiocurve_app::ui::{hearing_test, main_window, settings, theme};
use audiocurve_core::hearing_test::{Presentation, TestWarning};
use audiocurve_core::heartbeat::InstanceHeartbeat;
use audiocurve_core::outputs::OutputDevice;
use audiocurve_core::profile::Ear;
use audiocurve_core::store::ProfileStore;
use chrono::TimeZone;
use egui::{Pos2, Rect, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

const SIZE: Vec2 = Vec2::new(900.0, 720.0);

const LANGS: [Lang; 8] = [
    Lang::En,
    Lang::Sv,
    Lang::Da,
    Lang::Nb,
    Lang::Fi,
    Lang::De,
    Lang::Fr,
    Lang::Es,
];

/// The language is global; tests that read texts must not run while another switches it.
static LANG_LOCK: Mutex<()> = Mutex::new(());

struct Fixture {
    _lock: MutexGuard<'static, ()>,
    dir: tempfile::TempDir,
    store: ProfileStore,
    control: FakeControl,
    t: Instant,
}

fn model(lang: Lang) -> (Fixture, AppModel) {
    let lock = LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    i18n::set_lang(lang);
    let dir = tempfile::tempdir().unwrap();
    let store = ProfileStore::new(dir.path().to_path_buf());
    let (p, c) = fake();
    let mut t = Instant::now();
    let mut m = AppModel::new(
        p,
        store.clone(),
        Launch {
            from_login_item: false,
        },
        t,
    );
    for _ in 0..3 {
        t += Duration::from_millis(250);
        m.tick(t);
    }
    (
        Fixture {
            _lock: lock,
            dir,
            store,
            control: c,
            t,
        },
        m,
    )
}

/// 2026-11-16 at noon, local time.
fn fixed_date() -> SystemTime {
    chrono::Local
        .with_ymd_and_hms(2026, 11, 16, 12, 0, 0)
        .unwrap()
        .into()
}

fn phase(m: &mut AppModel) -> Phase {
    m.hearing().expect("session open").phase().clone()
}

/// Opens the test with a fixed random source: no catch trials, 2.5 s gaps.
fn open(m: &mut AppModel, t: Instant) {
    m.open_hearing_test_with_random(Box::new(|| 0.5), t);
}

/// Ticks deadline by deadline until the first tone plays.
fn until_tone(m: &mut AppModel, f: &mut Fixture) {
    for _ in 0..100 {
        if f.control.tone_log().iter().any(|e| e.starts_with("play:")) {
            return;
        }
        f.t = m.next_deadline().unwrap().max(f.t);
        m.tick(f.t);
    }
    panic!("no tone");
}

/// Runs the whole test with a listener that hears everything at or above 35 dB HL.
fn run_to_done(m: &mut AppModel, f: &mut Fixture) {
    run_with_listener(m, f, |p| p.level_dbfs.is_some() && p.level_hl >= 35.0);
}

/// Runs the whole test; `hears` answers each presentation, the silent ones too.
fn run_with_listener(
    m: &mut AppModel,
    f: &mut Fixture,
    mut hears: impl FnMut(&Presentation) -> bool,
) {
    m.hearing_start(f.t);
    let mut seen = f.control.tone_log().len();
    for _ in 0..100_000 {
        if matches!(phase(m), Phase::Done(_)) {
            return;
        }
        f.t = m.next_deadline().unwrap().max(f.t);
        m.tick(f.t);
        let log = f.control.tone_log();
        if log[seen..].iter().any(|e| e.starts_with("play:"))
            && let Phase::Running(p) = phase(m)
            && hears(&p)
        {
            m.hearing_respond(f.t);
        }
        seen = log.len();
    }
    panic!("did not finish");
}

fn harness(m: AppModel) -> Harness<'static, AppModel> {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_theme(egui::Theme::Light)
        .with_context_setup(theme::apply)
        .build_ui_state(
            |ui, m: &mut AppModel| hearing_test::show(ui, m, Instant::now()),
            m,
        );
    h.run();
    h
}

fn settings_harness(m: AppModel) -> Harness<'static, AppModel> {
    let mut h = Harness::builder()
        .with_size(Vec2::new(420.0, 300.0))
        .with_context_setup(theme::apply)
        .build_ui_state(|ui, m: &mut AppModel| settings::contents(ui, m), m);
    h.run();
    h
}

#[test]
fn each_hearing_phase_renders() {
    let (mut f, mut m) = model(Lang::En);
    open(&mut m, f.t);
    let mut h = harness(m);
    h.get_by_label("Before you start");
    h.get_by_label("Output: AirPods Pro");
    h.get_by_label("In-ear");
    h.render().expect("intro");

    let m = h.state_mut();
    m.hearing_start(f.t);
    until_tone(m, &mut f);
    h.run();
    h.get_by_label("I hear it");
    h.get_by_label("Press Space or click when you hear a tone.");
    h.get_by_label("1 / 24");
    h.render().expect("running");

    h.get_by_label("Pause").click();
    h.run();
    assert!(matches!(phase(h.state_mut()), Phase::Paused(_)));
    h.get_by_label("Paused");
    h.get_by_label("Resume");
    h.render().expect("paused");

    let m = h.state_mut();
    m.hearing_cancel(f.t);
    open(m, f.t);
    run_to_done(m, &mut f);
    h.run();
    h.get_by_label("Done");
    h.get_by_label("Relative to AirPods Pro");
    h.get_by_label("Audiogram");
    h.get_by_label("Use on AirPods Pro");
    h.render().expect("done");

    // A file where the profiles folder should be makes the save fail.
    let profiles = f.dir.path().join("profiles");
    let _ = std::fs::remove_dir_all(&profiles);
    std::fs::write(&profiles, b"").unwrap();
    h.get_by_label("Save").click();
    h.run();
    assert_eq!(phase(h.state_mut()), Phase::SaveFailed);
    h.get_by_label("The profile could not be saved.");
    h.get_by_label("Retry");
    h.render().expect("save failed");
}

fn speakers() -> OutputDevice {
    OutputDevice {
        uid: "speakers".into(),
        name: "Mac Studio Speakers".into(),
    }
}

#[test]
fn the_intro_names_the_current_output_after_a_switch() {
    let (mut f, mut m) = model(Lang::En);
    open(&mut m, f.t);
    m.hearing_start(f.t);
    until_tone(&mut m, &mut f);
    let mut h = harness(m);
    h.get_by_label("Output: AirPods Pro");

    f.control.set_outputs(vec![speakers()], Some("speakers"));
    f.control.emit(PlatformEvent::OutputsChanged);
    h.state_mut().tick(f.t);
    h.run();
    h.get_by_label("Before you start");
    h.get_by_label("Output: Mac Studio Speakers");

    f.control.set_outputs(vec![], None);
    f.control.emit(PlatformEvent::OutputsChanged);
    h.state_mut().tick(f.t);
    h.run();
    assert!(h.query_by_label_contains("Output: ").is_none());
    assert!(!h.state_mut().hearing().unwrap().can_start());
}

/// The output changed, and Start is clicked before the app has heard of it.
#[test]
fn start_on_another_output_than_shown_does_nothing() {
    let (f, mut m) = model(Lang::En);
    open(&mut m, f.t);
    let mut h = harness(m);
    h.get_by_label("Output: AirPods Pro");
    f.control.set_outputs(vec![speakers()], Some("speakers"));
    h.get_by_label("Start test").click();
    h.run();
    assert_eq!(phase(h.state_mut()), Phase::Intro);
    assert!(f.control.volume_log().is_empty());
    assert!(f.control.tone_log().is_empty());
    h.get_by_label("Output: Mac Studio Speakers");
}

#[test]
fn i_hear_it_button_responds() {
    let (mut f, mut m) = model(Lang::En);
    open(&mut m, f.t);
    m.hearing_start(f.t);
    until_tone(&mut m, &mut f);
    let Phase::Running(before) = phase(&mut m) else {
        panic!("not running");
    };
    let mut h = harness(m);
    h.get_by_label("I hear it").click();
    h.run();
    let Phase::Running(after) = phase(h.state_mut()) else {
        panic!("not running");
    };
    // Heard: the staircase goes down 10 dB for the next presentation.
    assert!(after.level_hl < before.level_hl, "{before:?} -> {after:?}");
}

#[test]
fn space_responds_once_per_press() {
    let (mut f, mut m) = model(Lang::En);
    open(&mut m, f.t);
    m.hearing_start(f.t);
    until_tone(&mut m, &mut f);
    let Phase::Running(before) = phase(&mut m) else {
        panic!("not running");
    };
    let mut h = harness(m);
    h.key_press(egui::Key::Space);
    h.run();
    let Phase::Running(after) = phase(h.state_mut()) else {
        panic!("not running");
    };
    assert!(after.level_hl < before.level_hl, "{before:?} -> {after:?}");
}

#[test]
fn done_screen_saves_with_default_name() {
    let (mut f, mut m) = model(Lang::En);
    open(&mut m, f.t);
    run_to_done(&mut m, &mut f);
    m.hearing().unwrap().set_test_date(fixed_date());
    let mut h = harness(m);
    h.get_by_label("Save").click();
    h.run();
    assert!(h.state_mut().hearing().is_none());
    let names: Vec<String> = f.store.list().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["AirPods Pro – 16 Nov 2026"]);
    // "Use on AirPods Pro" is on by default.
    assert!(
        h.state()
            .assignments
            .assignment("airpods")
            .and_then(|a| a.profile_id)
            .is_some()
    );
}

#[test]
fn a_failed_assignment_offers_a_retry_and_leaves_the_saved_name() {
    let (mut f, mut m) = model(Lang::En);
    open(&mut m, f.t);
    run_to_done(&mut m, &mut f);
    std::fs::create_dir(f.dir.path().join("assignments.json")).unwrap();
    let mut h = harness(m);
    h.get_by_label("Save").click();
    h.run();
    assert_eq!(phase(h.state_mut()), Phase::AssignFailed);
    h.get_by_label("The profile was saved, but could not be set for AirPods Pro.");
    assert!(
        h.query_by_label("The profile could not be saved.")
            .is_none()
    );
    assert!(h.query_by_label("Discard").is_none(), "it is saved already");
    assert!(h.get_by_label("Name").accesskit_node().is_disabled());
    h.get_by_label("Retry").click();
    h.run();
    assert_eq!(phase(h.state_mut()), Phase::AssignFailed);
    h.get_by_label("Close").click();
    h.run();
    assert!(h.state_mut().hearing().is_none());
    assert_eq!(f.store.list().len(), 1);
}

/// A listener that earns every warning for both ears: presses at silent presentations, hears
/// nothing at three frequencies, hears three others only on the way down, gives another 1 kHz
/// threshold at the retest and hears 2 kHz much worse in the left ear.
fn listener_with_every_warning() -> impl FnMut(&Presentation) -> bool {
    let mut previous: Option<(usize, f64)> = None;
    move |p| {
        if p.level_dbfs.is_none() {
            return true;
        }
        let going_down = previous.is_none_or(|(i, hl)| i != p.index || p.level_hl < hl);
        previous = Some((p.index, p.level_hl));
        match p.frequency_hz as i64 {
            125 | 250 | 8000 => false,
            500 | 750 | 6000 => going_down,
            1000 => p.level_hl >= if p.index % 12 == 1 { 20.0 } else { 40.0 },
            2000 if p.ear == Ear::Left => p.level_hl >= 60.0,
            _ => p.level_hl >= 10.0,
        }
    }
}

/// The main window at its smallest size, with the system's font or with Inter.
fn main_window_harness(m: AppModel, inter: bool) -> Harness<'static, AppModel> {
    let mut h = Harness::builder()
        .with_size(Vec2::from(main_window::MIN_WINDOW_SIZE))
        .with_theme(egui::Theme::Light)
        .with_context_setup(move |ctx: &egui::Context| {
            theme::apply(ctx);
            if inter {
                theme::use_inter(ctx);
            }
        })
        .build_ui_state(
            |ui, m: &mut AppModel| main_window::show(ui, m, Instant::now()),
            m,
        );
    h.run();
    h
}

/// The Audio Unit in another program would change the tones, and the app cannot detect it.
#[test]
fn the_intro_says_to_turn_off_the_audio_unit_in_other_apps() {
    let (f, mut m) = model(Lang::En);
    open(&mut m, f.t);
    let h = harness(m);
    h.get_by_label(
        "Turn off any system-wide EQ or sound enhancer, and the AudioCurve Audio Unit in other apps.",
    );
}

/// The intro in the smallest window, with a long output name and the warnings of an output whose
/// volume cannot be set after a stopped test: every line and the buttons are in view.
#[test]
fn the_intro_fits_the_smallest_window() {
    let view = Rect::from_min_size(Pos2::ZERO, Vec2::from(main_window::MIN_WINDOW_SIZE));
    let mut outside = Vec::new();
    for (lang, inter) in LANGS.into_iter().flat_map(|l| [(l, false), (l, true)]) {
        let (mut f, mut m) = model(lang);
        let headphones = OutputDevice {
            uid: "headphones".into(),
            name: "Sony WH-1000XM5 Bluetooth Headphones".into(),
        };
        f.control.set_outputs(vec![headphones], Some("headphones"));
        f.control.emit(PlatformEvent::OutputsChanged);
        m.tick(f.t);
        f.control.set_volume_settable(false);
        open(&mut m, f.t);
        m.hearing_start(f.t);
        until_tone(&mut m, &mut f);
        f.control.set_outputs(vec![speakers()], Some("speakers"));
        f.control.emit(PlatformEvent::OutputsChanged);
        m.tick(f.t);
        assert_eq!(phase(&mut m), Phase::Intro);
        assert!(m.hearing().unwrap().remind_volume_down());

        let h = main_window_harness(m, inter);
        let font = if inter { "Inter" } else { "system font" };
        for label in [
            tr(source(Wording::Mac, Text::TurnOffOtherProcessing)),
            tr("The test controls the level itself. Turn the volume back down when it ends."),
            tr("The test stopped because the output changed."),
            tr("Turn the volume back down now."),
            tr(
                "AudioCurve cannot set the volume of this output, so the level may be off. Set the volume to max yourself before you start.",
            ),
            tr("Start test"),
            tr("Cancel"),
        ] {
            let r = h.get_by_label(&label).rect();
            if !view.contains_rect(r) {
                outside.push(format!("{lang:?}, {font}, {label}: {r:?}"));
            }
        }
    }
    assert!(
        outside.is_empty(),
        "outside the window:\n{}",
        outside.join("\n")
    );
}

/// The results in the smallest window, with every warning, a long output name and a volume the
/// user turned up by hand: the name and the buttons are in view as they are, the warnings by
/// scrolling. Also with Inter, which is wider than the SF font.
#[test]
fn save_and_discard_stay_visible() {
    const OUTPUT: &str = "Sony WH-1000XM5 Bluetooth Headphones";
    let view = Rect::from_min_size(Pos2::ZERO, Vec2::from(main_window::MIN_WINDOW_SIZE));
    let mut outside = Vec::new();
    let mut check = |h: &mut Harness<AppModel>, inter: bool, state: &str, buttons: [&str; 2]| {
        h.run();
        let font = if inter { "Inter" } else { "system font" };
        let case = format!("{:?}, {font}, {state}", i18n::lang());
        let (name, assign) = (tr("Name"), trf("Use on %@", &[OUTPUT]));
        for label in [&name, &assign, &tr(buttons[0]), &tr(buttons[1])] {
            let r = h.get_by_label(label).rect();
            if !view.contains_rect(r) {
                outside.push(format!("{case}, {label}: {r:?}"));
            }
        }
        // The last warning can be brought into view above the form.
        let last =
            tr("The worse ear may be underestimated. An audiologist can measure it with masking.");
        h.get_by_label(&last).scroll_to_me();
        h.run();
        let r = h.get_by_label(&last).rect();
        if !view.contains_rect(r) || r.bottom() > h.get_by_label(&name).rect().top() {
            outside.push(format!("{case}, last warning: {r:?}"));
        }
    };
    for (lang, inter) in LANGS.into_iter().flat_map(|l| [(l, false), (l, true)]) {
        let (mut f, mut m) = model(lang);
        let headphones = OutputDevice {
            uid: "headphones".into(),
            name: OUTPUT.into(),
        };
        f.control.set_outputs(vec![headphones], Some("headphones"));
        f.control.emit(PlatformEvent::OutputsChanged);
        m.tick(f.t);
        f.control.set_volume_settable(false);
        m.open_hearing_test_with_random(Box::new(|| 0.0), f.t);
        run_with_listener(&mut m, &mut f, listener_with_every_warning());
        assert!(m.hearing().unwrap().remind_volume_down());
        let Phase::Done(r) = phase(&mut m) else {
            unreachable!()
        };
        assert_eq!(TestWarning::from_flags(&r.flags).len(), 8);
        let mut h = main_window_harness(m, inter);
        check(&mut h, inter, "done", ["Save", "Discard"]);

        // A file where the profiles folder should be makes the save fail.
        let profiles = f.dir.path().join("profiles");
        let _ = std::fs::remove_dir_all(&profiles);
        std::fs::write(&profiles, b"").unwrap();
        h.state_mut().hearing_save("Name", true);
        assert_eq!(phase(h.state_mut()), Phase::SaveFailed);
        check(&mut h, inter, "save failed", ["Retry", "Discard"]);

        // A folder where the assignments file should be makes only the assignment fail.
        std::fs::remove_file(&profiles).unwrap();
        std::fs::create_dir(f.dir.path().join("assignments.json")).unwrap();
        h.state_mut().hearing_save("Name", true);
        assert_eq!(phase(h.state_mut()), Phase::AssignFailed);
        check(&mut h, inter, "assign failed", ["Retry", "Close"]);
    }
    assert!(
        outside.is_empty(),
        "outside the window:\n{}",
        outside.join("\n")
    );
}

#[test]
fn blank_name_saves_under_the_localized_default_name() {
    let (mut f, mut m) = model(Lang::Sv);
    open(&mut m, f.t);
    run_to_done(&mut m, &mut f);
    m.hearing().unwrap().set_test_date(fixed_date());
    m.hearing_save("  ", false);
    let names: Vec<String> = f.store.list().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["AirPods Pro – 16 nov. 2026"]);
}

#[test]
fn another_host_is_named_by_its_app_name() {
    let (mut f, mut m) = model(Lang::En);
    f.store.write_heartbeat(&InstanceHeartbeat {
        pid: u32::MAX - 1,
        host_bundle_id: "com.example.mixer".into(),
        active: true,
        time: SystemTime::now(),
    });
    for _ in 0..12 {
        f.t += Duration::from_millis(250);
        m.tick(f.t);
    }
    open(&mut m, f.t);
    assert_eq!(m.hearing_blocking_host_name().as_deref(), Some("mixer"));
    let h = harness(m);
    h.get_by_label("AudioCurve is running in mixer. Quit it to start the test.");
}

#[test]
fn formatted_date_in_every_language() {
    let d = fixed_date();
    let expected = [
        (Lang::En, "16 Nov 2026"),
        (Lang::Sv, "16 nov. 2026"),
        (Lang::Da, "16. nov. 2026"),
        (Lang::Nb, "16. nov. 2026"),
        (Lang::Fi, "16.11.2026"),
        (Lang::De, "16. Nov. 2026"),
        (Lang::Fr, "16 nov. 2026"),
        (Lang::Es, "16 nov 2026"),
    ];
    for (lang, s) in expected {
        assert_eq!(formatted_date(d, lang), s, "{lang:?}");
    }
}

#[test]
fn formatted_date_time_appends_hours_and_minutes() {
    let d: SystemTime = chrono::Local
        .with_ymd_and_hms(2026, 3, 5, 9, 7, 0)
        .unwrap()
        .into();
    assert_eq!(formatted_date_time(d, Lang::En), "5 Mar 2026 09:07");
    assert_eq!(formatted_date_time(d, Lang::Fi), "5.3.2026 09:07");
}

#[test]
fn settings_hides_launch_at_login_in_foreground_mode() {
    let (f, mut m) = model(Lang::En);
    m.set_background_processing(false);
    let h = settings_harness(m);
    h.get_by_label("Process all sound in the background");
    h.get_by_label("Show in menu bar");
    assert!(h.query_by_label("Launch at login").is_none());
    h.get_by_label(
        "AudioCurve processes sound only while its window is open and Bypass is off. Closing the window quits AudioCurve.",
    );
    drop(h);
    drop(f);

    let (_f, mut m) = model(Lang::En);
    m.set_background_processing(true);
    let h = settings_harness(m);
    h.get_by_label("Launch at login");
    h.get_by_label("AudioCurve keeps processing what your Mac plays when its window is closed.");
}

#[test]
fn settings_toggles_change_the_settings() {
    let (_f, m) = model(Lang::En);
    assert!(m.settings.show_in_menu_bar);
    let mut h = settings_harness(m);
    h.get_by_label("Show in menu bar").click();
    h.run();
    assert!(!h.state().settings.show_in_menu_bar);
    h.get_by_label("Open AudioCurve from its app icon to get back to the window.");
    h.get_by_label("Launch at login").click();
    h.run();
    assert!(h.state().launch_at_login());
    h.get_by_label("Process all sound in the background")
        .click();
    h.run();
    assert!(!h.state().settings.background_processing);
    assert!(!h.state().launch_at_login());
}

#[test]
fn settings_disables_the_menu_bar_toggle_without_a_tray_host() {
    let (f, mut m) = model(Lang::En);
    f.control.set_tray_available(false);
    m.tick(f.t + Duration::from_millis(250));
    let mut h = settings_harness(m);
    h.get_by_label("This desktop shows no system tray icons.");
    h.get_by_label("Show in menu bar").click();
    h.run();
    assert!(
        h.state().settings.show_in_menu_bar,
        "a disabled toggle changes nothing"
    );
}

#[test]
fn linux_wording_shows_in_settings() {
    let lock = LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    i18n::set_lang(Lang::En);
    let dir = tempfile::tempdir().unwrap();
    let store = ProfileStore::new(dir.path().to_path_buf());
    let (mut p, _c) = fake();
    p.wording = audiocurve_app::platform::Wording::Linux;
    let m = AppModel::new(
        p,
        store,
        Launch {
            from_login_item: false,
        },
        Instant::now(),
    );
    let h = settings_harness(m);
    h.get_by_label("Show in system tray");
    assert!(h.query_by_label("Show in menu bar").is_none());
    h.get_by_label(
        "AudioCurve keeps processing what your computer plays when its window is closed.",
    );
    drop(lock);
}
