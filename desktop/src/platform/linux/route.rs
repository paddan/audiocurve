//! The `RouteBuilder` on Linux. A build makes sure AudioCurve's sink exists and is the
//! default, then (re)connects the output stream to the device; a teardown only disconnects
//! the output stream. The sink goes when no route follows within `RELEASE_GRACE`, or at once
//! when the builder (the route controller) is dropped.

use std::sync::Arc;

use audiocurve_core::route::{BuiltRoute, RouteBuildError, RouteBuilder};
use uuid::Uuid;

use super::audio::sink_for_uid;
use super::journal::Journal;
use super::pw::{Cmd, Pw};
use crate::engine::SharedEngine;

pub struct LinuxRouteBuilder {
    pub(super) pw: Arc<Pw>,
    pub(super) engine: SharedEngine,
    pub(super) journal: Journal,
}

impl RouteBuilder for LinuxRouteBuilder {
    fn build(&mut self, device_uid: &str) -> Result<Box<dyn BuiltRoute>, RouteBuildError> {
        let target = sink_for_uid(&self.pw.graph(), device_uid)
            .ok_or_else(|| RouteBuildError(format!("no sink for {device_uid}")))?;
        let route_id = Uuid::new_v4();
        self.pw.send(Cmd::EnsureSink {
            journal: self.journal.clone(),
        });
        self.pw.send(Cmd::Connect {
            route_id,
            uid: device_uid.to_string(),
            target,
            engine: self.engine.borrow().clone(),
        });
        Ok(Box::new(LinuxRoute {
            id: route_id,
            pw: self.pw.clone(),
        }))
    }
}

impl Drop for LinuxRouteBuilder {
    /// The route controller is gone (the app quits): no route can follow.
    fn drop(&mut self) {
        self.pw.send(Cmd::ReleaseSink);
    }
}

pub struct LinuxRoute {
    id: Uuid,
    pw: Arc<Pw>,
}

impl BuiltRoute for LinuxRoute {
    fn id(&self) -> Uuid {
        self.id
    }

    fn tear_down(self: Box<Self>) {
        self.pw.send(Cmd::Disconnect { route_id: self.id });
    }
}
