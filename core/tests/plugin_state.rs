mod support;

use audiocurve_core::plugin_state::PluginState;
use audiocurve_core::profile::{Audiogram, HearingProfile};
use audiocurve_core::store::types::WorkingCopy;
use support::{example_profile, points};
use uuid::Uuid;

fn state(profile: Option<HearingProfile>, source_id: Option<Uuid>) -> PluginState {
    PluginState { version: PluginState::CURRENT_VERSION, profile, source_id }
}

#[test]
fn round_trip() {
    let state = state(Some(example_profile()), Some(Uuid::new_v4()));
    let decoded = PluginState::decode(Some(&state.encode()));
    assert_eq!(decoded, state);
    assert!(decoded.profile.is_some());
}

#[test]
fn missing_data_yields_nil_profile() {
    assert!(PluginState::decode(None).profile.is_none());
}

#[test]
fn corrupt_data_yields_nil_profile() {
    assert!(PluginState::decode(Some(b"{")).profile.is_none());
}

#[test]
fn unknown_version_yields_nil_profile() {
    let state = PluginState { version: 99, ..state(Some(example_profile()), None) };
    assert!(PluginState::decode(Some(&state.encode())).profile.is_none());
}

#[test]
fn invalid_profile_yields_nil() {
    let mut p = HearingProfile::flat();
    p.left = points(&[125.0, 250.0, 500.0], 0.0);
    let _: &Audiogram = &p.left;
    let state = state(Some(p), None);
    assert!(PluginState::decode(Some(&state.encode())).profile.is_none());
}

#[test]
fn state_without_source_id_decodes() {
    let old = state(Some(example_profile()), None).encode();
    assert!(!String::from_utf8_lossy(&old).contains("sourceID"));
    let decoded = PluginState::decode(Some(&old));
    assert_eq!(decoded.profile, Some(example_profile()));
    assert_eq!(decoded.source_id, None);
}

#[test]
fn resolve_keeps_current_when_host_has_no_profile() {
    let current = Some(WorkingCopy { profile: example_profile(), source_id: Some(Uuid::new_v4()) });
    assert_eq!(PluginState::resolve(state(None, None), current.clone(), |_| false), current);
    assert_eq!(PluginState::resolve(state(None, Some(Uuid::new_v4())), current.clone(), |_| true), current);
    assert_eq!(PluginState::resolve(state(None, None), None, |_| false), None);
}

#[test]
fn resolve_prefers_host_profile_with_its_own_source() {
    let id = Uuid::new_v4();
    let current = WorkingCopy { profile: HearingProfile::flat(), source_id: Some(Uuid::new_v4()) };
    let host = WorkingCopy { profile: example_profile(), source_id: Some(id) };
    for current in [Some(current), None] {
        let got = PluginState::resolve(state(Some(example_profile()), Some(id)), current, |i| i == id);
        assert_eq!(got.as_ref(), Some(&host));
    }
}

#[test]
fn resolve_never_pairs_a_host_profile_with_the_current_source() {
    let known = Uuid::new_v4();
    let current = WorkingCopy { profile: HearingProfile::flat(), source_id: Some(known) };
    let without_source = WorkingCopy { profile: example_profile(), source_id: None };
    for source in [None, Some(Uuid::new_v4())] {
        let got =
            PluginState::resolve(state(Some(example_profile()), source), Some(current.clone()), |i| i == known);
        assert_eq!(got.as_ref(), Some(&without_source));
    }
}
