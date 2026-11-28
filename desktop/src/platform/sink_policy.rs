//! The default-output decisions of the Linux route, kept free of PipeWire so they are tested
//! everywhere. AudioCurve's sink becomes the default output while it processes; these decide
//! what to play to, when to follow the user's choice, and what to restore.

/// A real output sink (never AudioCurve's own).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sink {
    pub uid: String,
    /// WirePlumber's `priority.session`.
    pub priority: i64,
}

/// The output to play to when the chosen one is gone: the default from before AudioCurve took
/// over if it is still there, else the highest priority (ties: the smallest uid), else none.
pub fn fallback_output(remembered: Option<&str>, sinks: &[Sink]) -> Option<String> {
    if let Some(r) = remembered.filter(|r| sinks.iter().any(|s| s.uid == *r)) {
        return Some(r.to_string());
    }
    sinks
        .iter()
        .max_by(|a, b| a.priority.cmp(&b.priority).then_with(|| b.uid.cmp(&a.uid)))
        .map(|s| s.uid.clone())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefaultChange {
    /// The default is AudioCurve's own sink: nothing to do.
    Ignore,
    /// The user picked the output already played to: make AudioCurve's sink the default again.
    Reassert,
    /// The user picked another output: play to it, then make AudioCurve's sink the default.
    SwitchTo(String),
}

/// What to do when the default sink changes to `new_default` while `current` is played to.
pub fn on_default_changed(ours: &str, new_default: &str, current: Option<&str>) -> DefaultChange {
    if new_default == ours {
        DefaultChange::Ignore
    } else if Some(new_default) == current {
        DefaultChange::Reassert
    } else {
        DefaultChange::SwitchTo(new_default.to_string())
    }
}

/// At start: the configured default still names AudioCurve's sink after a run that did not exit
/// cleanly, so the journal's value is restored. Otherwise nothing.
pub fn startup_restore(
    configured: Option<&str>,
    ours: &str,
    journal: Option<&str>,
) -> Option<String> {
    match journal {
        Some(j) if configured == Some(ours) && j != ours => Some(j.to_string()),
        _ => None,
    }
}
