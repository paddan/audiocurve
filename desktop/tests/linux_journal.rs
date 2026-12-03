//! The journal of the user's configured default sink, kept while AudioCurve's sink is the
//! default so an unclean exit can be repaired at the next start.
#![cfg(target_os = "linux")]

use std::path::Path;

use audiocurve_app::platform::linux::journal::Journal;

#[test]
fn the_journal_round_trips_and_clears() {
    let dir = tempfile::tempdir().unwrap();
    let j = Journal::at(dir.path().join("audiocurve"));
    assert_eq!(j.read(), None);
    j.write("alsa_output.x");
    assert_eq!(j.read().as_deref(), Some("alsa_output.x"));
    j.clear();
    assert_eq!(j.read(), None);
}

#[test]
fn the_standard_journal_is_under_xdg_state_home() {
    // SAFETY: the only test in this binary that touches the environment.
    unsafe { std::env::set_var("XDG_STATE_HOME", "/tmp/s") };
    assert_eq!(
        Journal::standard().path(),
        Path::new("/tmp/s/audiocurve/default-sink")
    );
}
