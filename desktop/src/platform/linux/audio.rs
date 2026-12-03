//! `Audio` on Linux: the outputs PipeWire has, the default, and the route.

use std::sync::Arc;

use audiocurve_core::outputs::OutputDevice;
use audiocurve_core::route::RouteBuilder;
use audiocurve_core::store::natural_cmp;

use super::journal::{Journal, NO_DEFAULT};
use super::pw::{Cmd, Graph, Pw, SinkNode};
use super::route::LinuxRouteBuilder;
use crate::engine::SharedEngine;
use crate::platform::events::EventQueue;
use crate::platform::output_identity::{DeviceRef, RouteRef, output_name, output_uid};
use crate::platform::sink_policy::startup_restore;
use crate::platform::{Audio, PlatformEvent};

/// AudioCurve's own sink's `node.name`.
pub const OUR_SINK: &str = "audiocurve";

/// The output a sink plays to, or `None` for AudioCurve's own sink.
pub fn output_of(graph: &Graph, sink: &SinkNode) -> Option<OutputDevice> {
    if sink.name == OUR_SINK {
        return None;
    }
    // A sink without a device is an output only when it plays over the network (an AirPlay
    // speaker). Others (a loopback, a null sink for another app's effects) may play to the
    // default, which is AudioCurve's own sink, and loop AudioCurve into itself.
    let Some(device) = sink.device_id.and_then(|id| graph.devices.get(&id)) else {
        return sink.network.then(|| OutputDevice {
            uid: format!("net:{}", sink.name),
            name: if sink.description.is_empty() {
                sink.name.clone()
            } else {
                sink.description.clone()
            },
        });
    };
    let dev = DeviceRef {
        name: &device.name,
        description: &device.description,
        api: &device.api,
    };
    let route = device
        .output_routes
        .iter()
        .find(|r| Some(r.device) == sink.profile_device)
        .map(|r| RouteRef {
            name: &r.name,
            description: &r.description,
        });
    let mut name = output_name(&dev, route.as_ref(), device.output_routes.len());
    if name.is_empty() {
        name = sink.description.clone();
    }
    Some(OutputDevice {
        uid: output_uid(&dev, route.as_ref()),
        name,
    })
}

/// The `node.name` of the sink to play to for an output uid: the highest priority one when a
/// device has several sinks on the same route.
pub fn sink_for_uid(graph: &Graph, uid: &str) -> Option<String> {
    graph
        .sinks
        .iter()
        .filter(|s| output_of(graph, s).is_some_and(|o| o.uid == uid))
        .max_by_key(|s| s.priority)
        .map(|s| s.name.clone())
}

/// At start, before anything else: a run that did not exit cleanly left the configured
/// default naming AudioCurve's vanished sink, so the journaled one is put back.
pub fn restore_stale_default(pw: &Pw, journal: &Journal) {
    let configured = pw.graph().configured_sink;
    let journaled = journal.read();
    if let Some(back) = startup_restore(configured.as_deref(), OUR_SINK, journaled.as_deref()) {
        pw.send(Cmd::SetConfigured((back != NO_DEFAULT).then_some(back)));
    }
    // Either repaired now, or the user's default was never AudioCurve's: the journal is stale.
    journal.clear();
}

pub struct LinuxAudio {
    pw: Arc<Pw>,
    events: EventQueue,
    journal: Journal,
    /// Every output seen, for the name of one whose sink is briefly gone.
    known: std::sync::Mutex<Vec<OutputDevice>>,
}

impl LinuxAudio {
    /// With the journal at its standard place.
    pub fn new(pw: Arc<Pw>, events: EventQueue) -> LinuxAudio {
        LinuxAudio::with_journal(pw, events, Journal::standard())
    }

    pub fn with_journal(pw: Arc<Pw>, events: EventQueue, journal: Journal) -> LinuxAudio {
        restore_stale_default(&pw, &journal);
        LinuxAudio {
            pw,
            events,
            journal,
            known: Default::default(),
        }
    }

    /// Remembers an output for `last_output`.
    fn seen(&self, o: Option<OutputDevice>) -> Option<OutputDevice> {
        if let Some(o) = &o {
            let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
            known.retain(|k| k.uid != o.uid);
            known.push(o.clone());
        }
        o
    }

    /// The output `uid` as last seen, while its sink is away.
    fn last_output(&self, uid: &str) -> Option<OutputDevice> {
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        known.iter().find(|o| o.uid == uid).cloned()
    }

    /// Test hook: the device sink the output stream plays to.
    #[doc(hidden)]
    pub fn out_target(&self) -> Option<String> {
        self.pw
            .route()
            .out_target
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl Audio for LinuxAudio {
    fn outputs(&self) -> Vec<OutputDevice> {
        let graph = self.pw.graph();
        let mut outputs: Vec<OutputDevice> = Vec::new();
        for o in graph.sinks.iter().filter_map(|s| output_of(&graph, s)) {
            if !outputs.iter().any(|p| p.uid == o.uid) {
                outputs.push(o);
            }
        }
        outputs.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        outputs
    }

    /// While AudioCurve's sink is the default, the output the route plays to (or the one the
    /// user just picked); otherwise the desktop's default.
    /// While AudioCurve's sink is the default, the output the route plays to (or the one the
    /// user just picked); otherwise the desktop's default.
    fn current_output(&self) -> Option<OutputDevice> {
        let graph = self.pw.graph();
        let route = self.pw.route();
        if route.owned.load(std::sync::atomic::Ordering::Acquire) {
            let uid = route
                .playing_to
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()?;
            // The output stays the uid's while its sink is replaced (a Bluetooth profile
            // switch), under the name it had.
            return match sink_for_uid(&graph, &uid) {
                Some(n) => graph
                    .sinks
                    .iter()
                    .find(|s| s.name == n)
                    .and_then(|s| self.seen(output_of(&graph, s))),
                None => self.last_output(&uid),
            };
        }
        let name = graph.default_sink.clone()?;
        let sink = graph.sinks.iter().find(|s| s.name == name)?;
        self.seen(output_of(&graph, sink))
    }

    fn route_builder(&self, engine: SharedEngine) -> Box<dyn RouteBuilder> {
        Box::new(LinuxRouteBuilder {
            pw: self.pw.clone(),
            engine,
            journal: self.journal.clone(),
        })
    }

    fn poll_events(&mut self) -> Vec<PlatformEvent> {
        self.events.drain()
    }
}
