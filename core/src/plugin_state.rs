//! The profile a plugin instance keeps in its host's saved state (Swift `PluginState`).

use serde::{Deserialize, Serialize};

use uuid::Uuid;

use crate::profile::HearingProfile;
use crate::store::types::WorkingCopy;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginState {
    pub version: u32,
    pub profile: Option<HearingProfile>,
    /// The saved version `profile` came from. Absent in older states.
    #[serde(rename = "sourceID", default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<Uuid>,
}

impl PluginState {
    pub const CURRENT_VERSION: u32 = 1;

    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Never fails. Missing, corrupt, unknown-version or invalid data yields `profile == None`.
    pub fn decode(data: Option<&[u8]>) -> PluginState {
        let empty = PluginState { version: Self::CURRENT_VERSION, profile: None, source_id: None };
        let Some(state) = data.and_then(|d| serde_json::from_slice::<PluginState>(d).ok()) else { return empty };
        match &state.profile {
            Some(p) if state.version == Self::CURRENT_VERSION && p.validate().is_ok() => state,
            _ => empty,
        }
    }

    /// What an instance should hold after a host restores its state: a host-supplied profile wins,
    /// but an empty or foreign state must not wipe the one it already has. The host's profile never
    /// keeps the current source, or Save would overwrite an unrelated version; without a source of
    /// its own that `exists`, it has none.
    pub fn resolve(
        host: PluginState,
        current: Option<WorkingCopy>,
        exists: impl Fn(Uuid) -> bool,
    ) -> Option<WorkingCopy> {
        match host.profile {
            Some(profile) => Some(WorkingCopy { profile, source_id: host.source_id.filter(|&id| exists(id)) }),
            None => current,
        }
    }
}
