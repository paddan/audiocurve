//! `Volume` on Linux: a device's volume lives on its output route (`channelVolumes`, cubic in
//! PipeWire, linear here). Element 0 is the mean of the channels, 1…n the channels.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audiocurve_core::volume::{ElementRestore, VolumeSnapshot};

use super::audio::sink_for_uid;
use super::pw::{Cmd, Graph, Pw, RouteInfo};
use crate::platform::Volume;

/// A raised volume counts as max from this level up.
const MAX_THRESHOLD: f32 = 0.99;
/// How long a write may take to read back.
const SETTLE: Duration = Duration::from_millis(1000);

pub struct LinuxVolume {
    pw: Arc<Pw>,
}

impl LinuxVolume {
    pub fn new(pw: Arc<Pw>) -> LinuxVolume {
        LinuxVolume { pw }
    }

    fn route(&self, uid: &str) -> Option<(u32, RouteInfo)> {
        route_of(&self.pw.graph(), uid)
    }

    fn write(&self, device_id: u32, r: &RouteInfo, volumes: Vec<f32>) {
        self.pw.send(Cmd::SetRouteVolume {
            device_id,
            route_index: r.index,
            route_device: r.device,
            volumes,
            mute: None,
        });
    }

    /// Waits until the route of `uid` reads `ok`, or `SETTLE` passed.
    fn settle(&self, uid: &str, ok: impl Fn(&RouteInfo) -> bool) -> bool {
        let start = Instant::now();
        loop {
            if self.route(uid).is_some_and(|(_, r)| ok(&r)) {
                return true;
            }
            if start.elapsed() > SETTLE {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// The device and output route an output uid plays through.
fn route_of(graph: &Graph, uid: &str) -> Option<(u32, RouteInfo)> {
    let name = sink_for_uid(graph, uid)?;
    let sink = graph.sinks.iter().find(|s| s.name == name)?;
    let device = graph.devices.get(&sink.device_id?)?;
    let route = device
        .output_routes
        .iter()
        .find(|r| Some(r.device) == sink.profile_device)?;
    (!route.volumes.is_empty()).then(|| (device.id, route.clone()))
}

impl Volume for LinuxVolume {
    fn snapshot(&self, uid: &str) -> Option<VolumeSnapshot> {
        let (_, r) = self.route(uid)?;
        let mean = r.volumes.iter().sum::<f32>() / r.volumes.len() as f32;
        let mut scalars = BTreeMap::from([(0, mean)]);
        for (i, v) in r.volumes.iter().enumerate() {
            scalars.insert(i as u32 + 1, *v);
        }
        Some(VolumeSnapshot {
            device_uid: uid.to_string(),
            scalars,
            failed_attempts: 0,
        })
    }

    fn set_max(&mut self, s: &VolumeSnapshot) -> bool {
        let uid = s.device_uid.as_str();
        let Some((device_id, r)) = self.route(uid) else {
            return false;
        };
        if !s.has_exactly(0..=r.volumes.len() as u32) {
            eprintln!("AudioCurve: the volume of {uid} is not saved in full, so it is not raised");
            return false;
        }
        self.write(device_id, &r, vec![1.0; r.volumes.len()]);
        let ok = self.settle(uid, |r| r.volumes.iter().all(|v| *v >= MAX_THRESHOLD));
        if !ok {
            eprintln!("AudioCurve: could not set the volume of {uid} to max");
        }
        ok
    }

    /// The channels are written back; element 0 alone (the channels were restored before)
    /// sets every channel. A missing device reports every element `Failed`, so the snapshot
    /// stays pending and is retried.
    fn restore(&mut self, s: &VolumeSnapshot) -> BTreeMap<u32, ElementRestore> {
        let Some((device_id, r)) = self.route(&s.device_uid) else {
            return s
                .scalars
                .keys()
                .map(|&e| (e, ElementRestore::Failed))
                .collect();
        };
        let n = r.volumes.len() as u32;
        let channels: Vec<u32> = s.scalars.keys().copied().filter(|&e| e >= 1).collect();
        let mut target = r.volumes.clone();
        if channels.is_empty() {
            if let Some(v) = s.scalars.get(&0).filter(|v| v.is_finite()) {
                target = vec![v.clamp(0.0, 1.0); target.len()];
            }
        } else {
            for &e in channels.iter().filter(|&&e| e <= n) {
                let v = s.scalars[&e];
                if v.is_finite() {
                    target[e as usize - 1] = v.clamp(0.0, 1.0);
                }
            }
        }
        self.write(device_id, &r, target.clone());
        let written = self.settle(&s.device_uid, |r| {
            r.volumes.len() == target.len()
                && r.volumes
                    .iter()
                    .zip(&target)
                    .all(|(a, b)| (a - b).abs() < 0.01)
        });
        s.scalars
            .iter()
            .map(|(&e, v)| {
                let outcome = if (e > n) || !v.is_finite() {
                    ElementRestore::NotWritable
                } else if written {
                    ElementRestore::Restored
                } else {
                    ElementRestore::Failed
                };
                (e, outcome)
            })
            .collect()
    }

    fn is_muted(&self, uid: &str) -> bool {
        self.route(uid).is_some_and(|(_, r)| r.mute)
    }

    fn is_settable(&self, uid: &str) -> bool {
        self.route(uid).is_some()
    }

    fn is_ready(&self) -> bool {
        self.pw.is_connected()
    }
}
