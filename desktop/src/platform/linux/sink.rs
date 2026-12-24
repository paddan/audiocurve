//! AudioCurve's sink and the output stream, owned on the PipeWire thread.
//!
//! The sink (an input stream with `media.class = Audio/Sink`) lives as long as processing runs,
//! so the desktop's streams stay linked to it across route rebuilds. Each route only replaces
//! the output stream that plays the processed sound to a device. A lock-free ring carries the
//! samples from one to the other; both callbacks run on PipeWire's data thread and neither
//! allocates nor locks.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::spa::pod::Pod;
use pw::stream::{StreamFlags, StreamListener, StreamRc, StreamState};
use rtrb::{Consumer, Producer, RingBuffer};
use uuid::Uuid;

use super::audio::{OUR_SINK, output_of, sink_for_uid};
use super::journal::{Journal, NO_DEFAULT};
use super::pw::{Graph, SinkVolume};
use crate::engine::Engine;
use crate::platform::PlatformEvent;
use crate::platform::events::EventQueue;
use crate::platform::sink_policy::{Sink, fallback_output};

/// The route's rate. PipeWire resamples to and from the graph's rate, so the engine always
/// runs at this one.
pub const RATE: u32 = 48_000;
/// The sink and the output stream share this `node.group`, so PipeWire drives both from the
/// same device: unlinked nodes could otherwise run on two clocks that drift apart.
const GROUP: &str = "audiocurve";
const CHANNELS: usize = 2;
/// The largest quantum handled; PipeWire's default maximum is 2048.
const MAX_FRAMES: usize = 8192;
/// After the last route is torn down, the sink waits this long for the next one (a rebuild
/// tears down and builds in one go; a retry comes after 500 ms) before it is released.
pub const RELEASE_GRACE: Duration = Duration::from_millis(300);
/// After the user's default is given back, the sink stays this long, so WirePlumber moves the
/// desktop's streams to the device first: a player whose output vanishes under it may pause.
pub const LINGER: Duration = Duration::from_millis(500);
/// How long a replaced sink (a Bluetooth profile switch) may take to come back before the
/// route moves to another output.
pub const SINK_RETURN: Duration = Duration::from_secs(2);

/// What the UI side reads of the route. Written on the PipeWire thread only.
#[derive(Debug, Default)]
pub struct RouteState {
    /// AudioCurve's sink exists and is (meant to be) the configured default.
    pub owned: AtomicBool,
    /// The device sink's `node.name` the output stream plays to.
    pub out_target: Mutex<Option<String>>,
    /// The sink the app should play to: the output stream's target, or the one the user just
    /// picked in the desktop, or the fallback after the target vanished.
    pub playing_to: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Set on the data thread, reported on the PipeWire thread.
#[derive(Default)]
struct Flags {
    heard: AtomicBool,
    failed: AtomicBool,
}

/// A route's end of the ring, with its flags.
type Feed = (Producer<f32>, Arc<Flags>);

struct InData {
    feed: Option<Feed>,
    /// New routes' feeds from the PipeWire thread.
    handoff: Consumer<Feed>,
    /// Replaced feeds, dropped on the PipeWire thread rather than here.
    give_back: Producer<Feed>,
    quantum: Arc<AtomicUsize>,
}

struct SinkStream {
    stream: StreamRc,
    _listener: StreamListener<InData>,
    /// The sink's volume controls as PipeWire last reported them (PipeWire thread only).
    volume: Rc<RefCell<SinkVolume>>,
    handoff: Producer<Feed>,
    returned: Consumer<Feed>,
    quantum: Arc<AtomicUsize>,
    /// The sink still runs with nothing playing, to get its volume controls.
    waking: bool,
}

impl SinkStream {
    /// PipeWire (seen in 1.4) neither reports nor applies a volume on a sink that has never
    /// run, so the volume keys would do nothing until something plays. The sink therefore runs
    /// from the start, and is let idle once it has, since the engine would otherwise process
    /// silence all the time. The volume keeps working while it idles.
    fn settle(&mut self) {
        if self.waking
            && self.quantum.load(Ordering::Relaxed) > 0
            && !self.volume.borrow().volumes.is_empty()
        {
            self.waking = false;
            let idle = properties! { "node.always-process" => "false" };
            // SAFETY: the stream is alive, this is the PipeWire thread, and PipeWire copies the
            // properties. pipewire-rs has no safe wrapper.
            unsafe {
                pw::sys::pw_stream_update_properties(
                    self.stream.as_raw_ptr(),
                    idle.dict().as_raw_ptr(),
                );
            }
            // The graph takes the property into account only when it is recalculated.
            let _ = self.stream.set_active(false);
            let _ = self.stream.set_active(true);
        }
    }
}

struct OutData {
    ring: Consumer<f32>,
    engine: Arc<Engine>,
    l: Vec<f32>,
    r: Vec<f32>,
    quantum: Arc<AtomicUsize>,
    flags: Arc<Flags>,
}

struct OutStream {
    route_id: Uuid,
    stream: StreamRc,
    _listener: StreamListener<OutData>,
    flags: Arc<Flags>,
    works_reported: bool,
    failed_reported: bool,
}

impl Drop for OutStream {
    fn drop(&mut self) {
        let _ = self.stream.disconnect();
    }
}

impl Drop for SinkStream {
    fn drop(&mut self) {
        let _ = self.stream.disconnect();
    }
}

/// What the owner needs from the rest of the PipeWire thread.
pub trait Defaults {
    /// Writes `default.configured.audio.sink`; `None` removes it.
    fn set_configured(&self, sink: Option<&str>);
}

pub struct SinkOwner {
    core: pw::core::CoreRc,
    events: EventQueue,
    state: Arc<RouteState>,
    journal: Option<Journal>,
    sink: Option<SinkStream>,
    out: Option<OutStream>,
    release_at: Option<Instant>,
    /// The released sink is destroyed then.
    drop_at: Option<Instant>,
    /// The output played to has had no sink since then, while its device is still there.
    gone_since: Option<Instant>,
    /// A rebuild was asked for this route, after its sink was replaced.
    stalled_reported: Option<Uuid>,
    /// The user's default was given back since the sink was last ensured.
    gave_back: bool,
    /// The node id of the sink the output stream was linked to (a replaced sink keeps its
    /// name but not its id, and `node.dont-reconnect` leaves the stream unlinked).
    out_sink_id: Option<u32>,
    /// The next connects that fail, for tests.
    failing_connects: u32,
}

impl SinkOwner {
    pub fn new(core: pw::core::CoreRc, events: EventQueue, state: Arc<RouteState>) -> SinkOwner {
        SinkOwner {
            core,
            events,
            state,
            journal: None,
            sink: None,
            out: None,
            release_at: None,
            drop_at: None,
            gone_since: None,
            stalled_reported: None,
            out_sink_id: None,
            gave_back: false,
            failing_connects: 0,
        }
    }

    /// The sink exists and is not on its way out.
    pub fn owns_sink(&self) -> bool {
        self.sink.is_some() && self.drop_at.is_none()
    }

    /// The route whose output stream exists, if one does.
    pub fn route_id(&self) -> Option<Uuid> {
        self.out.as_ref().map(|o| o.route_id)
    }

    /// The sink's volume controls, once it exists, has run and has reported them. Before its
    /// first quantum PipeWire can report 100 % and ignore what is written; the mirror would
    /// take that for the user's choice and set the device to 100 %.
    pub fn sink_volume(&self) -> Option<SinkVolume> {
        let sink = self.sink.as_ref()?;
        if sink.quantum.load(Ordering::Relaxed) == 0 {
            return None;
        }
        let v = sink.volume.borrow().clone();
        (!v.volumes.is_empty()).then_some(v)
    }

    /// The desktop's slider shows `volumes` (linear) and `mute`; the samples pass at unity.
    pub fn set_sink_volume(&self, volumes: &[f32], mute: bool) {
        let Some(sink) = self.sink.as_ref() else {
            return;
        };
        let cubic: Vec<f32> = volumes.iter().map(|v| v.clamp(0.0, 1.0).powi(3)).collect();
        let s = &sink.stream;
        let _ = s.set_control(spa::sys::SPA_PROP_channelVolumes, &cubic);
        let _ = s.set_control(spa::sys::SPA_PROP_mute, &[if mute { 1.0 } else { 0.0 }]);
        let _ = s.set_control(spa::sys::SPA_PROP_softVolumes, &vec![1.0; volumes.len()]);
        let _ = s.set_control(spa::sys::SPA_PROP_softMute, &[0.0]);
    }

    /// The sink the route plays to (or is about to).
    pub fn playing_to(&self) -> Option<String> {
        lock(&self.state.playing_to).clone()
    }

    /// Creates the sink once, journals the user's configured default and makes the sink the
    /// configured default.
    pub fn ensure_sink(&mut self, journal: Journal, graph: &Graph, defaults: &dyn Defaults) {
        self.release_at = None;
        // A released sink still lingering is taken back.
        self.drop_at = None;
        self.gave_back = false;
        if self.sink.is_none() {
            match self.create_sink() {
                Ok(s) => self.sink = Some(s),
                Err(e) => {
                    eprintln!("audiocurve: creating the sink failed: {e}");
                    return;
                }
            }
        }
        if journal.read().is_none() {
            match graph.configured_sink.as_deref() {
                Some(OUR_SINK) => {}
                Some(c) => journal.write(c),
                None => journal.write(NO_DEFAULT),
            }
        }
        self.journal = Some(journal);
        self.state.owned.store(true, Ordering::Release);
        if graph.configured_sink.as_deref() != Some(OUR_SINK) {
            defaults.set_configured(Some(OUR_SINK));
        }
    }

    /// Makes the next `n` connects fail as if PipeWire refused the output stream, for tests.
    pub(super) fn fail_next_connects(&mut self, n: u32) {
        self.failing_connects = n;
    }

    /// (Re)creates the output stream to the device sink `target`.
    pub fn connect(&mut self, route_id: Uuid, uid: String, target: String, engine: Arc<Engine>) {
        self.gone_since = None;
        self.out_sink_id = None;
        self.release_at = None;
        self.out = None;
        let Some(sink) = self.sink.as_mut() else {
            self.fail_connect(route_id, uid);
            return;
        };
        let (producer, consumer) = RingBuffer::<f32>::new(MAX_FRAMES * CHANNELS * 4);
        let flags = Arc::new(Flags::default());
        if sink.handoff.push((producer, flags.clone())).is_err() {
            // The sink stopped reading, so nothing would reach the output. The next route gets
            // a new sink.
            eprintln!("audiocurve: the sink's handoff ring is full");
            self.sink = None;
            self.fail_connect(route_id, uid);
            return;
        }
        let created = if self.failing_connects > 0 {
            self.failing_connects -= 1;
            Err("a test asked for it".into())
        } else {
            create_out(
                &self.core,
                &target,
                engine,
                consumer,
                sink.quantum.clone(),
                flags.clone(),
            )
        };
        match created {
            Ok((stream, listener)) => {
                self.out = Some(OutStream {
                    route_id,
                    stream,
                    _listener: listener,
                    flags,
                    works_reported: false,
                    failed_reported: false,
                });
                *lock(&self.state.out_target) = Some(target);
                *lock(&self.state.playing_to) = Some(uid);
            }
            Err(e) => {
                eprintln!("audiocurve: creating the output stream failed: {e}");
                self.fail_connect(route_id, uid);
            }
        }
    }

    /// The route has no output stream, so the desktop would play into nothing: the user's
    /// default is given back after `RELEASE_GRACE`, unless another connect follows. Until then
    /// `uid` stays the output to play to, so the route is tried again for it.
    fn fail_connect(&mut self, route_id: Uuid, uid: String) {
        *lock(&self.state.out_target) = None;
        *lock(&self.state.playing_to) = Some(uid);
        self.release_at = Some(Instant::now() + RELEASE_GRACE);
        self.events.push(PlatformEvent::RenderFailed { route_id });
    }

    /// Destroys the output stream of `route_id`, if it is the current one. The sink stays for
    /// `RELEASE_GRACE`, then it is released unless another route was connected.
    pub fn disconnect(&mut self, route_id: Uuid) {
        if self.out.as_ref().is_some_and(|o| o.route_id == route_id) {
            self.out = None;
            *lock(&self.state.out_target) = None;
            if self.sink.is_some() {
                self.release_at = Some(Instant::now() + RELEASE_GRACE);
            }
        }
    }

    /// Gives the user's default back and destroys both streams.
    pub fn release(&mut self, graph: &Graph, defaults: &dyn Defaults) {
        self.release_at = None;
        self.out = None;
        let had_sink = self.sink.is_some() && self.drop_at.is_none();
        if self.sink.is_some() && self.drop_at.is_none() {
            self.drop_at = Some(Instant::now() + LINGER);
        }
        *lock(&self.state.out_target) = None;
        *lock(&self.state.playing_to) = None;
        self.state.owned.store(false, Ordering::Release);
        let journaled = self.journal.as_ref().and_then(Journal::read);
        // Once per ownership: a second release right after (quit releases twice) would still
        // see the stale "audiocurve" and replace the user's own default with a fallback.
        let stale = graph.configured_sink.as_deref() == Some(OUR_SINK);
        if !self.gave_back && (had_sink || journaled.is_some() || stale) {
            // The user's own default when it is still there, even one that is not an output
            // (a virtual sink); otherwise the best real output.
            let back = if journaled.as_deref() == Some(NO_DEFAULT) {
                // The user never chose one: WirePlumber picks again, as before AudioCurve.
                None
            } else {
                journaled
                    .filter(|j| j != OUR_SINK && graph.sinks.iter().any(|s| &s.name == j))
                    .or_else(|| fallback_output(OUR_SINK, None, &sinks_of(graph)))
            };
            defaults.set_configured(back.as_deref());
            self.gave_back = true;
        }
        if let Some(j) = &self.journal {
            j.clear();
        }
    }

    /// The configured default changed while the sink is owned. Picking another output there
    /// moves the route to it; picking a sink that is not an output (no device) makes AudioCurve
    /// step aside, since playing into it could loop back into AudioCurve.
    pub fn configured_changed(
        &mut self,
        new: Option<&str>,
        graph: &Graph,
        defaults: &dyn Defaults,
    ) {
        if !self.owns_sink() {
            return;
        }
        let Some(new) = new else {
            defaults.set_configured(Some(OUR_SINK));
            return;
        };
        if new == OUR_SINK {
            return;
        }
        if let Some(j) = &self.journal {
            j.write(new);
        }
        let picked = graph
            .sinks
            .iter()
            .find(|s| s.name == new)
            .and_then(|s| output_of(graph, s));
        let current = lock(&self.state.playing_to).clone();
        match picked {
            Some(o) if Some(&o.uid) == current.as_ref() => defaults.set_configured(Some(OUR_SINK)),
            Some(o) => {
                *lock(&self.state.playing_to) = Some(o.uid);
                defaults.set_configured(Some(OUR_SINK));
                self.events.push(PlatformEvent::OutputsChanged);
            }
            None => {
                *lock(&self.state.playing_to) = None;
                self.events.push(PlatformEvent::OutputsChanged);
            }
        }
    }

    /// The graph changed. The output played to keeps its uid when its sink is replaced on the
    /// same device (a Bluetooth profile switch): the route is rebuilt onto the new sink. Only
    /// when the device is gone, or its sink does not come back within `SINK_RETURN`, does the
    /// route move to the fallback output.
    pub fn graph_changed(&mut self, graph: &Graph) {
        if !self.owns_sink() {
            return;
        }
        let Some(uid) = lock(&self.state.playing_to).clone() else {
            return;
        };
        if let Some(name) = sink_for_uid(graph, &uid) {
            // Back after being gone (PipeWire may even reuse the node id): the output stream's
            // link went with it.
            let was_gone = self.gone_since.take().is_some();
            let target = lock(&self.state.out_target).clone();
            let id = graph.sinks.iter().find(|s| s.name == name).map(|s| s.id);
            let replaced = was_gone
                || match (self.out_sink_id, id) {
                    (Some(old), Some(new)) => old != new,
                    _ => false,
                };
            if self.out.is_some() && target.as_deref() == Some(name.as_str()) && !replaced {
                self.out_sink_id = id;
            }
            if let Some(o) = &self.out
                && (target.as_deref() != Some(name.as_str()) || replaced)
                && self.stalled_reported != Some(o.route_id)
            {
                self.stalled_reported = Some(o.route_id);
                self.events.push(PlatformEvent::RouteStalled {
                    route_id: o.route_id,
                });
            }
            return;
        }
        let device_there = graph
            .devices
            .values()
            .any(|d| uid == d.name || uid.starts_with(&format!("{}#", d.name)));
        let since = *self.gone_since.get_or_insert_with(Instant::now);
        if device_there && since.elapsed() < SINK_RETURN {
            return;
        }
        self.fall_back(graph);
    }

    fn fall_back(&mut self, graph: &Graph) {
        self.gone_since = None;
        let journaled = self.journal.as_ref().and_then(Journal::read);
        let next = fallback_output(OUR_SINK, journaled.as_deref(), &sinks_of(graph))
            .and_then(|name| graph.sinks.iter().find(|s| s.name == name))
            .and_then(|s| output_of(graph, s))
            .map(|o| o.uid);
        *lock(&self.state.playing_to) = next;
        self.events.push(PlatformEvent::OutputsChanged);
    }

    /// Runs every few tens of milliseconds on the PipeWire thread.
    pub fn tick(&mut self, graph: &Graph, defaults: &dyn Defaults) {
        if let Some(sink) = self.sink.as_mut() {
            while sink.returned.pop().is_ok() {}
            sink.settle();
        }
        if let Some(o) = self.out.as_mut() {
            if !o.works_reported && o.flags.heard.load(Ordering::Relaxed) {
                o.works_reported = true;
                self.events.push(PlatformEvent::CaptureWorks);
            }
            if !o.failed_reported && o.flags.failed.load(Ordering::Relaxed) {
                o.failed_reported = true;
                self.events.push(PlatformEvent::RenderFailed {
                    route_id: o.route_id,
                });
            }
            if !o.failed_reported && matches!(o.stream.state(), StreamState::Error(_)) {
                o.failed_reported = true;
                self.events.push(PlatformEvent::RenderFailed {
                    route_id: o.route_id,
                });
            }
        }
        if self.owns_sink() && self.gone_since.is_some_and(|t| t.elapsed() >= SINK_RETURN) {
            self.fall_back(graph);
        }
        if self.drop_at.is_some_and(|t| Instant::now() >= t) {
            self.drop_at = None;
            self.sink = None;
        }
        if self.release_at.is_some_and(|t| Instant::now() >= t) && self.out.is_none() {
            self.release(graph, defaults);
        }
    }

    fn create_sink(&self) -> Result<SinkStream, String> {
        let stream = StreamRc::new(
            self.core.clone(),
            OUR_SINK,
            properties! {
                *pw::keys::MEDIA_TYPE => "Audio",
                *pw::keys::MEDIA_CLASS => "Audio/Sink",
                *pw::keys::NODE_NAME => OUR_SINK,
                *pw::keys::NODE_DESCRIPTION => "AudioCurve",
                "node.virtual" => "true",
                // Until its first quantum; see `SinkStream::settle`.
                "node.always-process" => "true",
                "node.latency" => format!("256/{RATE}"),
                // One group with the output stream: one driver, one clock for both.
                "node.group" => GROUP,
            },
        )
        .map_err(|e| e.to_string())?;
        let (handoff, handoff_rx) = RingBuffer::<Feed>::new(64);
        let (give_back, returned) = RingBuffer::<Feed>::new(64);
        let quantum = Arc::new(AtomicUsize::new(0));
        let data = InData {
            feed: None,
            handoff: handoff_rx,
            give_back,
            quantum: quantum.clone(),
        };
        let volume: Rc<RefCell<SinkVolume>> = Rc::new(RefCell::new(SinkVolume {
            volumes: Vec::new(),
            mute: false,
            soft_volumes: Vec::new(),
            soft_mute: false,
        }));
        let slot = volume.clone();
        let listener = stream
            .add_local_listener_with_user_data(data)
            .process(|s, d| d.process(s))
            // On the PipeWire thread; it must not touch the data thread's `InData`.
            .control_info(move |_, _, id, control| {
                // SAFETY: PipeWire passes a valid control for the duration of the call.
                let Some(c) = (unsafe { control.as_ref() }) else {
                    return;
                };
                let values: &[f32] = if c.values.is_null() || c.n_values == 0 {
                    &[]
                } else {
                    // SAFETY: `values` holds `n_values` floats.
                    unsafe { std::slice::from_raw_parts(c.values, c.n_values as usize) }
                };
                let mut v = slot.borrow_mut();
                match id {
                    spa::sys::SPA_PROP_channelVolumes => {
                        v.volumes = values.iter().map(|c| c.max(0.0).cbrt()).collect()
                    }
                    spa::sys::SPA_PROP_softVolumes => v.soft_volumes = values.to_vec(),
                    spa::sys::SPA_PROP_mute => v.mute = values.first().is_some_and(|m| *m >= 0.5),
                    spa::sys::SPA_PROP_softMute => {
                        v.soft_mute = values.first().is_some_and(|m| *m >= 0.5)
                    }
                    _ => {}
                }
            })
            .register()
            .map_err(|e| e.to_string())?;
        let format = format_pod();
        let mut params = [Pod::from_bytes(&format).ok_or("format pod")?];
        stream
            .connect(
                spa::utils::Direction::Input,
                None,
                StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS,
                &mut params,
            )
            .map_err(|e| e.to_string())?;
        Ok(SinkStream {
            stream,
            _listener: listener,
            handoff,
            returned,
            quantum,
            volume,
            waking: true,
        })
    }
}

/// The sinks the route may fall back to: real outputs only.
fn sinks_of(graph: &Graph) -> Vec<Sink> {
    graph
        .sinks
        .iter()
        .filter(|s| output_of(graph, s).is_some())
        .map(|s| Sink {
            uid: s.name.clone(),
            priority: s.priority,
        })
        .collect()
}

impl InData {
    /// Data thread: copies the desktop's sound into the current ring.
    fn process(&mut self, s: &pw::stream::Stream) {
        super::mark_data_thread();
        while let Ok(f) = self.handoff.pop() {
            if let Some(old) = self.feed.replace(f) {
                let _ = self.give_back.push(old);
            }
        }
        let Some(mut b) = s.dequeue_buffer() else {
            return;
        };
        let d = &mut b.datas_mut()[0];
        let (offset, size) = (d.chunk().offset() as usize, d.chunk().size() as usize);
        let Some(bytes) = d.data() else {
            return;
        };
        let end = (offset + size).min(bytes.len());
        let bytes = &bytes[offset.min(end)..end];
        let samples = bytes.len() / 4;
        self.quantum.store(samples / CHANNELS, Ordering::Relaxed);
        let Some((ring, flags)) = self.feed.as_mut() else {
            return;
        };
        let mut heard = false;
        for c in bytes.as_chunks::<4>().0 {
            let v = f32::from_le_bytes(*c);
            heard |= v != 0.0;
            if ring.push(v).is_err() {
                break;
            }
        }
        if heard {
            flags.heard.store(true, Ordering::Relaxed);
        }
    }
}

impl OutData {
    /// Data thread: plays one quantum, processed, or silence while the ring has too little.
    fn process(&mut self, s: &pw::stream::Stream) {
        super::mark_data_thread();
        let Some(mut b) = s.dequeue_buffer() else {
            return;
        };
        let d = &mut b.datas_mut()[0];
        let Some(bytes) = d.data() else {
            return;
        };
        let room = bytes.len() / (4 * CHANNELS);
        // The input side runs in the same cycle, so its quantum is this cycle's (the buffer
        // can be larger). `pw_buffer.requested` would say it directly, but needs PipeWire
        // 0.3.49, newer than Ubuntu 22.04's.
        let mut frames = self.quantum.load(Ordering::Relaxed);
        if frames == 0 {
            frames = 1024;
        }
        let frames = frames.min(room).min(MAX_FRAMES);
        let need = frames * CHANNELS;
        let (l, r) = (&mut self.l[..frames], &mut self.r[..frames]);
        if self.ring.slots() >= need {
            if let Ok(chunk) = self.ring.read_chunk(need) {
                let (a, b) = chunk.as_slices();
                for (i, v) in a.iter().chain(b).enumerate() {
                    if i % 2 == 0 {
                        l[i / 2] = *v
                    } else {
                        r[i / 2] = *v
                    }
                }
                chunk.commit_all();
            }
            // More than a few quanta waiting means the two sides drifted apart: drop the
            // surplus rather than keep the latency.
            let surplus = self.ring.slots().saturating_sub(need * 3);
            if surplus > 0
                && let Ok(chunk) = self.ring.read_chunk(surplus - surplus % CHANNELS)
            {
                chunk.commit_all();
            }
            if !self.flags.failed.load(Ordering::Relaxed) {
                let engine = &self.engine;
                let max = engine.max_frames().max(1);
                let ok = catch_unwind(AssertUnwindSafe(|| {
                    let mut at = 0;
                    while at < frames {
                        let n = (frames - at).min(max);
                        // SAFETY: only this data thread processes with this engine, in blocks of
                        // at most `max_frames`.
                        unsafe { engine.process(&mut l[at..at + n], &mut r[at..at + n]) };
                        at += n;
                    }
                }))
                .is_ok();
                if !ok {
                    self.flags.failed.store(true, Ordering::Relaxed);
                }
            }
            if self.flags.failed.load(Ordering::Relaxed) {
                l.fill(0.0);
                r.fill(0.0);
            }
        } else {
            l.fill(0.0);
            r.fill(0.0);
        }
        for i in 0..frames {
            bytes[i * 8..i * 8 + 4].copy_from_slice(&l[i].to_le_bytes());
            bytes[i * 8 + 4..i * 8 + 8].copy_from_slice(&r[i].to_le_bytes());
        }
        let c = d.chunk_mut();
        *c.offset_mut() = 0;
        *c.stride_mut() = (4 * CHANNELS) as _;
        *c.size_mut() = (frames * 4 * CHANNELS) as _;
    }
}

fn create_out(
    core: &pw::core::CoreRc,
    target: &str,
    engine: Arc<Engine>,
    ring: Consumer<f32>,
    quantum: Arc<AtomicUsize>,
    flags: Arc<Flags>,
) -> Result<(StreamRc, StreamListener<OutData>), String> {
    let stream = StreamRc::new(
        core.clone(),
        "audiocurve-out",
        properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Playback",
            *pw::keys::NODE_NAME => "audiocurve-out",
            *pw::keys::NODE_DESCRIPTION => "AudioCurve output",
            "target.object" => target,
            "node.dont-reconnect" => "true",
            "node.latency" => format!("256/{RATE}"),
            "node.group" => GROUP,
        },
    )
    .map_err(|e| e.to_string())?;
    let data = OutData {
        ring,
        engine,
        l: vec![0.0; MAX_FRAMES],
        r: vec![0.0; MAX_FRAMES],
        quantum,
        flags,
    };
    let listener = stream
        .add_local_listener_with_user_data(data)
        .process(|s, d| d.process(s))
        .register()
        .map_err(|e| e.to_string())?;
    let format = format_pod();
    let mut params = [Pod::from_bytes(&format).ok_or("format pod")?];
    stream
        .connect(
            spa::utils::Direction::Output,
            None,
            StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS,
            &mut params,
        )
        .map_err(|e| e.to_string())?;
    Ok((stream, listener))
}

/// F32LE stereo (FL, FR) at `RATE`.
pub fn format_pod() -> Vec<u8> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(RATE);
    info.set_channels(CHANNELS as u32);
    let mut pos = [0u32; spa::param::audio::MAX_CHANNELS];
    pos[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
    pos[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    info.set_position(pos);
    let obj = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(obj),
    )
    .map(|(c, _)| c.into_inner())
    .unwrap_or_default()
}
