//! The PipeWire thread: one `MainLoop` that owns every PipeWire object the app makes, a view of
//! the graph (sinks, their devices and routes, the default) that other threads read as a
//! snapshot, and a channel of commands to it.

use std::cell::Cell;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pipewire as pw;
use pw::device::{Device, DeviceChangeMask, DeviceListener};
use pw::metadata::{Metadata, MetadataListener};
use pw::node::{Node, NodeListener, NodeState};
use pw::spa;
use pw::spa::pod::serialize::PodSerializer;
use pw::spa::pod::{
    Object, Pod, Property, PropertyFlags, Value, ValueArray, deserialize::PodDeserializer,
};
use pw::types::ObjectType;

use super::audio::{OUR_SINK, sink_for_uid};
use super::journal::Journal;
use super::sink::{Defaults, RouteState, SinkOwner};
use super::tone::{ToneCmd, ToneState, ToneStream, start_tone};
use crate::engine::Engine;
use crate::platform::PlatformEvent;
use crate::platform::events::EventQueue;
use uuid::Uuid;

/// A snapshot of the parts of the graph the app cares about.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub sinks: Vec<SinkNode>,
    pub devices: BTreeMap<u32, DeviceInfo>,
    /// `node.name` of the sink the desktop plays to now (`default.audio.sink`).
    pub default_sink: Option<String>,
    /// `node.name` the user (or the app) chose as default (`default.configured.audio.sink`).
    pub configured_sink: Option<String>,
    pub streams_running: Vec<StreamNode>,
    /// AudioCurve's own sink's volume, while it exists.
    pub sink_volume: Option<SinkVolume>,
}

/// What a sink node's `Props` say about its volume.
#[derive(Clone, Debug, PartialEq)]
pub struct SinkVolume {
    /// Linear 0…1 per channel (`channelVolumes` cube-rooted): what the desktop's slider shows.
    pub volumes: Vec<f32>,
    pub mute: bool,
    /// What is applied to the samples; AudioCurve keeps these at 1.0.
    pub soft_volumes: Vec<f32>,
    pub soft_mute: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SinkNode {
    pub id: u32,
    pub name: String,
    pub description: String,
    /// The `Audio/Device` object this sink belongs to (not stable across restarts).
    pub device_id: Option<u32>,
    /// `card.profile.device`: which of the device's routes this sink plays through.
    pub profile_device: Option<i32>,
    pub priority: i64,
    /// `audio.rate`, when the sink states it.
    pub rate: Option<u32>,
    /// `api.bluez5.codec` of a Bluetooth sink, such as `sbc` or `msbc`.
    pub bluez_codec: Option<String>,
    /// `node.network`: it plays over the network (AirPlay, RTP), not to a local device.
    pub network: bool,
    /// Its input ports, one per channel. 0 until the session manager has set it up.
    pub channels: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceInfo {
    pub id: u32,
    pub name: String,
    pub description: String,
    /// `device.api`, such as `alsa` or `bluez5`.
    pub api: String,
    /// The active output routes, one per profile device.
    pub output_routes: Vec<RouteInfo>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RouteInfo {
    pub index: i32,
    /// The profile device this route serves (matches `SinkNode::profile_device`).
    pub device: i32,
    pub name: String,
    pub description: String,
    /// Linear 0…1 per channel: the cube root of PipeWire's `channelVolumes`.
    pub volumes: Vec<f32>,
    pub mute: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StreamNode {
    pub id: u32,
    pub app_name: String,
    pub node_name: String,
}

/// Commands to the PipeWire thread.
pub enum Cmd {
    /// Releases the sink if it is owned, then stops the thread.
    Quit,
    /// Creates AudioCurve's sink once, journals the configured default in `journal` and makes
    /// the sink the configured default.
    EnsureSink {
        journal: Journal,
    },
    /// (Re)creates the output stream to the device sink `target`, running `engine`.
    Connect {
        route_id: Uuid,
        /// The output's uid, which outlives the sink's node (`target`).
        uid: String,
        target: String,
        engine: Arc<Engine>,
    },
    /// Destroys `route_id`'s output stream; the sink stays for `RELEASE_GRACE`.
    Disconnect {
        route_id: Uuid,
    },
    /// Gives the user's default back and destroys both streams.
    ReleaseSink,
    /// Writes `default.configured.audio.sink`, or removes it (a stale default repaired at
    /// start).
    SetConfigured(Option<String>),
    /// Writes a device route's volume (linear 0…1 per channel) and, if given, its mute.
    SetRouteVolume {
        device_id: u32,
        route_index: i32,
        route_device: i32,
        volumes: Vec<f32>,
        mute: Option<bool>,
    },
    /// Starts the hearing test's tone stream to the device sink `target`.
    StartTone {
        target: String,
        commands: rtrb::Consumer<ToneCmd>,
        state: Arc<ToneState>,
    },
    StopTone,
    /// Makes the next output streams fail to be created, for tests.
    #[doc(hidden)]
    FailNextConnects(u32),
    /// Answers on the channel once the server has seen every command before this one.
    Flush(std::sync::mpsc::Sender<()>),
}

/// The handle to the PipeWire thread. Dropping it releases the sink and stops the thread.
pub struct Pw {
    graph: Arc<Mutex<Graph>>,
    /// `graph` is the server's: false from a lost connection until the new graph is read.
    connected: Arc<AtomicBool>,
    route: Arc<RouteState>,
    tx: Mutex<pw::channel::Sender<Cmd>>,
    thread: Option<JoinHandle<()>>,
}

impl Pw {
    /// Connects to the session's PipeWire on a new thread, and returns once the graph has been
    /// read. `events` gets `OutputsChanged` whenever sinks, devices, their output routes or
    /// the default change.
    pub fn start(events: EventQueue) -> Result<Pw, String> {
        let graph: Arc<Mutex<Graph>> = Arc::default();
        let connected: Arc<AtomicBool> = Arc::default();
        let route: Arc<RouteState> = Arc::default();
        let (tx, rx) = pw::channel::channel::<Cmd>();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let (thread_graph, thread_route) = (graph.clone(), route.clone());
        let thread_connected = connected.clone();
        let thread = std::thread::Builder::new()
            .name("pipewire".into())
            .spawn(move || {
                if let Err(e) = run(
                    thread_graph,
                    thread_connected,
                    thread_route,
                    events,
                    rx,
                    &ready_tx,
                ) {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Pw {
                graph,
                connected,
                route,
                tx: Mutex::new(tx),
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("PipeWire did not answer".into()),
        }
    }

    pub fn graph(&self) -> Graph {
        lock(&self.graph).clone()
    }

    /// The server is there and its graph is read. While it is not, `graph` is the old one and
    /// commands do nothing.
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    /// The route as the PipeWire thread last left it.
    pub fn route(&self) -> &RouteState {
        &self.route
    }

    pub fn send(&self, cmd: Cmd) {
        // The thread only stops when dropped, so a failed send means it already died.
        let _ = lock(&self.tx).send(cmd);
    }

    /// Gives the user's default output back and waits (up to `timeout`) until PipeWire has it.
    /// For the ways out that cannot wait for the route to wind down: signals and panics.
    pub fn release_now(&self, timeout: Duration) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(Cmd::ReleaseSink);
        self.send(Cmd::Flush(tx));
        let _ = rx.recv_timeout(timeout);
        // The sink lingers while WirePlumber moves the streams; the process may end after this.
        std::thread::sleep(super::sink::LINGER.min(timeout));
    }
}

impl Drop for Pw {
    fn drop(&mut self) {
        self.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What `OutputsChanged` is about: a change here is one, a volume change is not.
#[derive(Default, PartialEq)]
struct Outline {
    sinks: Vec<(String, Option<u32>, Option<i32>)>,
    routes: Vec<(u32, String, String, i32)>,
    default_sink: Option<String>,
}

impl Outline {
    fn of(g: &Graph) -> Outline {
        Outline {
            sinks: g
                .sinks
                .iter()
                .map(|s| (s.name.clone(), s.device_id, s.profile_device))
                .collect(),
            routes: g
                .devices
                .values()
                .flat_map(|d| {
                    d.output_routes
                        .iter()
                        .map(|r| (d.id, d.name.clone(), r.name.clone(), r.device))
                })
                .collect(),
            default_sink: g.default_sink.clone(),
        }
    }
}

/// The proxies the app has bound, kept alive with their listeners.
#[derive(Default)]
struct Objects {
    nodes: HashMap<u32, (Node, NodeListener)>,
    devices: HashMap<u32, (Device, DeviceListener)>,
    metadata: Option<(u32, Metadata, MetadataListener)>,
}

/// State shared by the listeners on the PipeWire thread.
struct Shared {
    graph: Arc<Mutex<Graph>>,
    events: EventQueue,
    outline: RefCell<Outline>,
    objects: RefCell<Objects>,
    owner: RefCell<SinkOwner>,
    mirror: RefCell<Mirror>,
    core: pw::core::CoreRc,
    tone: RefCell<Option<ToneStream>>,
}

impl Shared {
    /// Changes the graph and queues `OutputsChanged` when its outline changed.
    fn update(&self, f: impl FnOnce(&mut Graph)) {
        let (outline, graph) = {
            let mut g = lock(&self.graph);
            f(&mut g);
            (Outline::of(&g), g.clone())
        };
        let changed = *self.outline.borrow() != outline;
        if changed {
            *self.outline.borrow_mut() = outline;
            self.events.push(PlatformEvent::OutputsChanged);
            self.owner.borrow_mut().graph_changed(&graph);
        }
    }

    fn graph(&self) -> Graph {
        lock(&self.graph).clone()
    }

    fn handle(&self, cmd: Cmd) {
        let graph = self.graph();
        let mut owner = self.owner.borrow_mut();
        match cmd {
            Cmd::Quit => owner.release(&graph, self),
            Cmd::EnsureSink { journal } => owner.ensure_sink(journal, &graph, self),
            Cmd::Connect {
                route_id,
                uid,
                target,
                engine,
            } => owner.connect(route_id, uid, target, engine),
            Cmd::Disconnect { route_id } => owner.disconnect(route_id),
            Cmd::ReleaseSink => owner.release(&graph, self),
            Cmd::SetConfigured(sink) => self.set_configured(sink.as_deref()),
            Cmd::SetRouteVolume {
                device_id,
                route_index,
                route_device,
                volumes,
                mute,
            } => self.set_route_volume(device_id, route_index, route_device, &volumes, mute),
            Cmd::StartTone {
                target,
                commands,
                state,
            } => {
                *self.tone.borrow_mut() = None;
                match start_tone(&self.core, &target, commands, state) {
                    Ok(t) => *self.tone.borrow_mut() = Some(t),
                    Err(e) => eprintln!("AudioCurve: the tone stream failed: {e}"),
                }
            }
            Cmd::StopTone => *self.tone.borrow_mut() = None,
            Cmd::FailNextConnects(n) => owner.fail_next_connects(n),
            Cmd::Flush(_) => {}
        }
    }
}

impl Defaults for Shared {
    fn set_configured(&self, sink: Option<&str>) {
        let objects = self.objects.borrow();
        let Some((_, metadata, _)) = objects.metadata.as_ref() else {
            eprintln!("audiocurve: no default metadata to set the default sink in");
            return;
        };
        let value = sink.map(|s| serde_json::json!({ "name": s }).to_string());
        metadata.set_property(
            0,
            "default.configured.audio.sink",
            value.as_ref().map(|_| "Spa:String:JSON"),
            value.as_deref(),
        );
    }
}

const SINK: &str = "Audio/Sink";
const STREAM: &str = "Stream/Output/Audio";
/// How often the PipeWire thread reports the data thread's flags and checks the sink's
/// release.
const TICK: Duration = Duration::from_millis(50);
const QUIT_WAIT: Duration = Duration::from_millis(600);

/// How often a lost connection to PipeWire is tried again.
const RECONNECT: Duration = Duration::from_millis(500);

/// A core error that means the connection to the server is gone (PipeWire was restarted or
/// stopped): `-EPIPE`, `-ECONNRESET` or `-ENOTCONN`.
fn connection_lost(id: u32, res: i32) -> bool {
    id == pw::core::PW_ID_CORE && matches!(res, -32 | -104 | -107)
}

/// How a session with the server ended.
enum Ended {
    Quit,
    /// The connection broke while `route`'s output stream existed.
    Lost {
        route: Option<Uuid>,
    },
}

/// Serves sessions with the server until `Quit`. When the connection breaks, everything made
/// on it is dropped, the thread connects again (every `RECONNECT`), and once the new graph is
/// read it reports `OutputsChanged` and, for the route that was live, `RouteStalled`, so the
/// route controller builds it again. The journal is left alone meanwhile: it still holds the
/// user's own default for the next release.
fn run(
    graph: Arc<Mutex<Graph>>,
    connected: Arc<AtomicBool>,
    route: Arc<RouteState>,
    events: EventQueue,
    rx: pw::channel::Receiver<Cmd>,
    ready: &std::sync::mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    pw::init();
    let main_loop = pw::main_loop::MainLoopRc::new(None).map_err(|e| e.to_string())?;
    let context = pw::context::ContextRc::new(&main_loop, None).map_err(|e| e.to_string())?;
    let mut core = context.connect_rc(None).map_err(|e| e.to_string())?;
    let mut rx = rx;
    let first_ready = ready.clone();
    let now_connected = connected.clone();
    let mut on_ready: Box<dyn Fn()> = Box::new(move || {
        now_connected.store(true, Ordering::Release);
        let _ = first_ready.send(Ok(()));
    });
    let mut first = true;
    loop {
        let (ended, back) = session(&main_loop, core, &graph, &route, &events, rx, on_ready);
        rx = back;
        connected.store(false, Ordering::Release);
        let lost = match ended {
            Ok(Ended::Quit) => return Ok(()),
            Ok(Ended::Lost { route }) => route,
            Err(e) if first => return Err(e),
            Err(e) => {
                eprintln!("audiocurve: PipeWire: {e}");
                None
            }
        };
        first = false;
        eprintln!("audiocurve: lost the connection to PipeWire; connecting again");
        let Some((c, back, lost)) = reconnect(&main_loop, &context, rx, lost) else {
            return Ok(());
        };
        eprintln!("audiocurve: connected to PipeWire again");
        (core, rx) = (c, back);
        // The new server's graph is read from scratch; nothing of the old one is owned now.
        *lock(&graph) = Graph::default();
        route.owned.store(false, Ordering::Release);
        *lock(&route.out_target) = None;
        *lock(&route.playing_to) = None;
        let events = events.clone();
        let now_connected = connected.clone();
        on_ready = Box::new(move || {
            now_connected.store(true, Ordering::Release);
            events.push(PlatformEvent::OutputsChanged);
            if let Some(route_id) = lost {
                events.push(PlatformEvent::RouteStalled { route_id });
            }
        });
    }
}

/// Waits for the server to come back. Meanwhile `Quit` ends the wait (`None`) and `Flush` is
/// answered at once; a route connected or disconnected meanwhile becomes the one to rebuild.
/// The other commands have nothing to act on.
fn reconnect(
    main_loop: &pw::main_loop::MainLoopRc,
    context: &pw::context::ContextRc,
    rx: pw::channel::Receiver<Cmd>,
    lost: Option<Uuid>,
) -> Option<(pw::core::CoreRc, pw::channel::Receiver<Cmd>, Option<Uuid>)> {
    let quit = Rc::new(Cell::new(false));
    let route = Rc::new(Cell::new(lost));
    let core: Rc<RefCell<Option<pw::core::CoreRc>>> = Rc::default();
    let receiver = {
        let (quit, route, weak) = (quit.clone(), route.clone(), main_loop.downgrade());
        rx.attach(main_loop.loop_(), move |cmd| match cmd {
            Cmd::Quit => {
                quit.set(true);
                if let Some(l) = weak.upgrade() {
                    l.quit();
                }
            }
            Cmd::Flush(done) => {
                let _ = done.send(());
            }
            Cmd::Connect { route_id, .. } => route.set(Some(route_id)),
            Cmd::Disconnect { route_id } if route.get() == Some(route_id) => route.set(None),
            _ => {}
        })
    };
    let timer = {
        let (core, context, weak) = (core.clone(), context.clone(), main_loop.downgrade());
        main_loop.loop_().add_timer(move |_| {
            if core.borrow().is_some() {
                return;
            }
            if let Ok(c) = context.connect_rc(None) {
                *core.borrow_mut() = Some(c);
                if let Some(l) = weak.upgrade() {
                    l.quit();
                }
            }
        })
    };
    if let Err(e) = timer
        .update_timer(Some(RECONNECT), Some(RECONNECT))
        .into_result()
    {
        eprintln!("audiocurve: cannot wait for PipeWire: {e}");
        return None;
    }
    main_loop.run();
    drop(timer);
    let rx = receiver.deattach();
    if quit.get() {
        return None;
    }
    let core = core.borrow_mut().take()?;
    Some((core, rx, route.get()))
}

/// One session with the server, until `Quit` or the connection breaks. Gives the command
/// channel back for the next one.
fn session(
    main_loop: &pw::main_loop::MainLoopRc,
    core: pw::core::CoreRc,
    graph: &Arc<Mutex<Graph>>,
    route: &Arc<RouteState>,
    events: &EventQueue,
    rx: pw::channel::Receiver<Cmd>,
    on_ready: Box<dyn Fn()>,
) -> (Result<Ended, String>, pw::channel::Receiver<Cmd>) {
    let registry = match core.get_registry_rc() {
        Ok(r) => r,
        Err(e) => return (Err(e.to_string()), rx),
    };

    let shared = Rc::new(Shared {
        graph: graph.clone(),
        events: events.clone(),
        outline: RefCell::default(),
        objects: RefCell::default(),
        owner: RefCell::new(SinkOwner::new(core.clone(), events.clone(), route.clone())),
        mirror: RefCell::default(),
        core: core.clone(),
        tone: RefCell::default(),
    });

    let _registry_listener = {
        let (registry_weak, shared) = (registry.downgrade(), shared.clone());
        let shared_rm = shared.clone();
        registry
            .add_listener_local()
            .global(move |obj| {
                let Some(registry) = registry_weak.upgrade() else {
                    return;
                };
                let prop = |k: &str| obj.props.and_then(|p| p.get(k));
                match obj.type_ {
                    // Every node: a client's stream may get its `media.class` only after it is announced.
                    ObjectType::Node => {
                        let Ok(node) = registry.bind::<Node, _>(obj) else {
                            return;
                        };
                        let listener = node_listener(&node, obj.id, Rc::downgrade(&shared));
                        shared
                            .objects
                            .borrow_mut()
                            .nodes
                            .insert(obj.id, (node, listener));
                    }
                    ObjectType::Device if prop("media.class") == Some("Audio/Device") => {
                        let Ok(device) = registry.bind::<Device, _>(obj) else {
                            return;
                        };
                        let listener = device_listener(&device, obj.id, Rc::downgrade(&shared));
                        device.subscribe_params(&[spa::param::ParamType::Route]);
                        shared
                            .objects
                            .borrow_mut()
                            .devices
                            .insert(obj.id, (device, listener));
                    }
                    ObjectType::Metadata if prop("metadata.name") == Some("default") => {
                        let Ok(metadata) = registry.bind::<Metadata, _>(obj) else {
                            return;
                        };
                        let listener = metadata_listener(&metadata, Rc::downgrade(&shared));
                        shared.objects.borrow_mut().metadata = Some((obj.id, metadata, listener));
                    }
                    _ => {}
                }
            })
            .global_remove(move |id| {
                let mut o = shared_rm.objects.borrow_mut();
                let node = o.nodes.remove(&id).is_some();
                let device = o.devices.remove(&id).is_some();
                if o.metadata.as_ref().is_some_and(|(m, _, _)| *m == id) {
                    o.metadata = None;
                }
                drop(o);
                if node || device {
                    shared_rm.update(|g| {
                        g.sinks.retain(|s| s.id != id);
                        g.streams_running.retain(|s| s.id != id);
                        g.devices.remove(&id);
                        if !g.sinks.iter().any(|s| s.name == OUR_SINK) {
                            g.sink_volume = None;
                        }
                    });
                }
            })
            .register()
    };

    // Ready after two round trips: the first binds every global, the second brings their
    // info, params and metadata.
    let pending: Rc<RefCell<Option<(pw::spa::utils::result::AsyncSeq, u8)>>> = Rc::default();
    let lost = Rc::new(Cell::new(false));
    let on_ready: Rc<dyn Fn()> = Rc::from(on_ready);
    let _core_listener = {
        let (core_weak, pending, ready) = (core.downgrade(), pending.clone(), on_ready.clone());
        let (lost, loop_weak) = (lost.clone(), main_loop.downgrade());
        core.add_listener_local()
            .error(move |id, _seq, res, message| {
                if connection_lost(id, res) {
                    eprintln!("audiocurve: PipeWire: {message}");
                    lost.set(true);
                    if let Some(l) = loop_weak.upgrade() {
                        l.quit();
                    }
                }
            })
            .done(move |id, seq| {
                if id != pw::core::PW_ID_CORE {
                    return;
                }
                let mut p = pending.borrow_mut();
                match *p {
                    Some((s, 1)) if s == seq => {
                        *p = core_weak
                            .upgrade()
                            .and_then(|c| c.sync(0).ok())
                            .map(|s| (s, 2));
                    }
                    Some((s, 2)) if s == seq => {
                        *p = None;
                        ready();
                    }
                    _ => {}
                }
            })
            .register()
    };
    match core.sync(0) {
        Ok(seq) => *pending.borrow_mut() = Some((seq, 1)),
        Err(e) => return (Err(e.to_string()), rx),
    }

    // On `Quit`: release, then stop once the server has the release's metadata write (or
    // after `QUIT_WAIT` if it does not answer).
    let quit_seq: Rc<Cell<Option<pw::spa::utils::result::AsyncSeq>>> = Rc::default();
    let quit_deadline: Rc<Cell<Option<std::time::Instant>>> = Rc::default();
    type Flushes = Vec<(
        pw::spa::utils::result::AsyncSeq,
        std::sync::mpsc::Sender<()>,
    )>;
    let flushes: Rc<RefCell<Flushes>> = Rc::default();
    let _quit_listener = {
        let (weak, quit_seq, flushes) = (main_loop.downgrade(), quit_seq.clone(), flushes.clone());
        core.add_listener_local()
            .done(move |id, seq| {
                if id == pw::core::PW_ID_CORE {
                    flushes.borrow_mut().retain(|(s, done)| {
                        if *s == seq {
                            let _ = done.send(());
                        }
                        *s != seq
                    });
                }
                if id == pw::core::PW_ID_CORE
                    && quit_seq.get() == Some(seq)
                    && let Some(l) = weak.upgrade()
                {
                    l.quit();
                }
            })
            .register()
    };
    let receiver = {
        let (shared, core) = (shared.clone(), core.clone());
        let quit_deadline = quit_deadline.clone();
        let flushes = flushes.clone();
        rx.attach(main_loop.loop_(), move |cmd| {
            if let Cmd::Flush(done) = cmd {
                match core.sync(0) {
                    Ok(seq) => flushes.borrow_mut().push((seq, done)),
                    Err(_) => {
                        let _ = done.send(());
                    }
                }
                return;
            }
            let quit = matches!(cmd, Cmd::Quit);
            shared.handle(cmd);
            if quit {
                // The released sink lingers (`LINGER`) while WirePlumber moves the streams.
                quit_deadline.set(Some(std::time::Instant::now() + QUIT_WAIT));
            }
        })
    };

    let timer = {
        let (shared, weak, quit_deadline) =
            (shared.clone(), main_loop.downgrade(), quit_deadline.clone());
        main_loop.loop_().add_timer(move |_| {
            if quit_deadline
                .get()
                .is_some_and(|t| std::time::Instant::now() >= t)
                && let Some(l) = weak.upgrade()
            {
                l.quit();
            }
            let graph = shared.graph();
            shared.owner.borrow_mut().tick(&graph, &*shared);
            let v = shared.owner.borrow().sink_volume();
            if graph.sink_volume != v {
                shared.update(|g| g.sink_volume = v);
            }
            shared.mirror();
        })
    };
    if let Err(e) = timer.update_timer(Some(TICK), Some(TICK)).into_result() {
        return (Err(e.to_string()), receiver.deattach());
    }

    main_loop.run();
    // A quit under way wins: its `Quit` was already taken from the channel.
    let ended = if lost.get() && quit_deadline.get().is_none() {
        // Whoever waits for a flush hears now: this server will not answer.
        for (_, done) in flushes.borrow_mut().drain(..) {
            let _ = done.send(());
        }
        Ended::Lost {
            route: shared.owner.borrow().route_id(),
        }
    } else {
        Ended::Quit
    };
    *shared.tone.borrow_mut() = None;
    *shared.objects.borrow_mut() = Objects::default();
    (Ok(ended), receiver.deattach())
}

fn node_listener(node: &Node, id: u32, shared: Weak<Shared>) -> NodeListener {
    // A later info event carries only the props that changed: keep them all.
    let known: RefCell<HashMap<String, String>> = RefCell::default();
    node.add_listener_local()
        .info(move |info| {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            if let Some(changed) = info.props() {
                let mut k = known.borrow_mut();
                for (key, value) in changed.iter() {
                    k.insert(key.to_owned(), value.to_owned());
                }
            }
            let props = known.borrow();
            let get = |k: &str| props.get(k).cloned();
            let running = matches!(info.state(), NodeState::Running);
            match props.get("media.class").map(String::as_str) {
                Some(SINK) => {
                    let sink = SinkNode {
                        id,
                        name: get("node.name").unwrap_or_default(),
                        description: get("node.description")
                            .or_else(|| get("node.nick"))
                            .unwrap_or_default(),
                        device_id: get("device.id").and_then(|v| v.parse().ok()),
                        profile_device: get("card.profile.device").and_then(|v| v.parse().ok()),
                        priority: get("priority.session")
                            .or_else(|| get("priority.driver"))
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0),
                        rate: get("audio.rate").and_then(|v| v.parse().ok()),
                        bluez_codec: get("api.bluez5.codec"),
                        network: get("node.network").as_deref() == Some("true"),
                        channels: info.n_input_ports(),
                    };
                    shared.update(|g| match g.sinks.iter_mut().find(|s| s.id == id) {
                        Some(s) => *s = sink,
                        None => {
                            g.sinks.push(sink);
                            g.sinks.sort_by_key(|s| s.id);
                        }
                    });
                }
                Some(STREAM) => {
                    let stream = StreamNode {
                        id,
                        app_name: get("application.name").unwrap_or_default(),
                        node_name: get("node.name").unwrap_or_default(),
                    };
                    shared.update(|g| {
                        g.streams_running.retain(|s| s.id != id);
                        if running {
                            g.streams_running.push(stream);
                        }
                    });
                }
                _ => {}
            }
        })
        .register()
}

fn device_listener(device: &Device, id: u32, shared: Weak<Shared>) -> DeviceListener {
    let shared_param = shared.clone();
    device
        .add_listener_local()
        .info(move |info| {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let Some(props) = info.props() else {
                return;
            };
            // PipeWire does not send a subscribed param again when it changes, only an info
            // event saying it did: ask for the routes again.
            if info.change_mask().contains(DeviceChangeMask::PARAMS)
                && info
                    .params()
                    .iter()
                    .any(|p| p.id() == spa::param::ParamType::Route)
                && let Some((d, _)) = shared.objects.borrow().devices.get(&id)
            {
                d.enum_params(0, Some(spa::param::ParamType::Route), 0, u32::MAX);
            }
            if !info.change_mask().contains(DeviceChangeMask::PROPS) {
                return;
            }
            let get = |k: &str| props.get(k).map(str::to_owned).unwrap_or_default();
            let (name, description, api) = (
                get("device.name"),
                get("device.description"),
                get("device.api"),
            );
            shared.update(|g| {
                let d = g.devices.entry(id).or_default();
                d.id = id;
                d.name = name;
                d.description = description;
                d.api = api;
            });
        })
        .param(move |_seq, kind, _index, _next, param| {
            if kind != spa::param::ParamType::Route {
                return;
            }
            let Some(route) = param.and_then(parse_output_route) else {
                return;
            };
            let Some(shared_param) = shared_param.upgrade() else {
                return;
            };
            shared_param.update(|g| {
                let d = g.devices.entry(id).or_default();
                d.id = id;
                match d
                    .output_routes
                    .iter_mut()
                    .find(|r| r.device == route.device)
                {
                    Some(r) => *r = route,
                    None => {
                        d.output_routes.push(route);
                        d.output_routes.sort_by_key(|r| r.device);
                    }
                }
            });
            shared_param.mirror();
        })
        .register()
}

/// A `Route` param, when it is an output route.
fn parse_output_route(pod: &Pod) -> Option<RouteInfo> {
    let (_, Value::Object(obj)) = PodDeserializer::deserialize_any_from(pod.as_bytes()).ok()?
    else {
        return None;
    };
    let mut route = RouteInfo {
        index: -1,
        device: -1,
        name: String::new(),
        description: String::new(),
        volumes: Vec::new(),
        mute: false,
    };
    let mut output = false;
    for p in obj.properties {
        match (p.key, p.value) {
            (spa::sys::SPA_PARAM_ROUTE_index, Value::Int(v)) => route.index = v,
            (spa::sys::SPA_PARAM_ROUTE_device, Value::Int(v)) => route.device = v,
            (spa::sys::SPA_PARAM_ROUTE_direction, Value::Id(d)) => {
                output = d.0 == spa::sys::SPA_DIRECTION_OUTPUT
            }
            (spa::sys::SPA_PARAM_ROUTE_name, Value::String(v)) => route.name = v,
            (spa::sys::SPA_PARAM_ROUTE_description, Value::String(v)) => route.description = v,
            (spa::sys::SPA_PARAM_ROUTE_props, Value::Object(props)) => {
                for q in props.properties {
                    match (q.key, q.value) {
                        (
                            spa::sys::SPA_PROP_channelVolumes,
                            Value::ValueArray(ValueArray::Float(v)),
                        ) => route.volumes = v.into_iter().map(|c| c.max(0.0).cbrt()).collect(),
                        (spa::sys::SPA_PROP_mute, Value::Bool(m)) => route.mute = m,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    output.then_some(route)
}

fn prop(key: u32, value: Value) -> Property {
    Property {
        key,
        flags: PropertyFlags::empty(),
        value,
    }
}

fn cubic(volumes: &[f32]) -> Value {
    Value::ValueArray(ValueArray::Float(
        volumes.iter().map(|v| v.clamp(0.0, 1.0).powi(3)).collect(),
    ))
}

fn serialize(obj: Object) -> Vec<u8> {
    PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(obj))
        .map(|(c, _)| c.into_inner())
        .unwrap_or_default()
}

/// A `Route` param that sets the route's volume (linear) and mute, and saves them.
fn route_volume_pod(index: i32, device: i32, volumes: &[f32], mute: Option<bool>) -> Vec<u8> {
    let mut props = Vec::new();
    if !volumes.is_empty() {
        props.push(prop(spa::sys::SPA_PROP_channelVolumes, cubic(volumes)));
    }
    if let Some(m) = mute {
        props.push(prop(spa::sys::SPA_PROP_mute, Value::Bool(m)));
    }
    serialize(Object {
        type_: spa::sys::SPA_TYPE_OBJECT_ParamRoute,
        id: spa::sys::SPA_PARAM_Route,
        properties: vec![
            prop(spa::sys::SPA_PARAM_ROUTE_index, Value::Int(index)),
            prop(spa::sys::SPA_PARAM_ROUTE_device, Value::Int(device)),
            prop(
                spa::sys::SPA_PARAM_ROUTE_props,
                Value::Object(Object {
                    type_: spa::sys::SPA_TYPE_OBJECT_Props,
                    id: spa::sys::SPA_PARAM_Route,
                    properties: props,
                }),
            ),
            prop(spa::sys::SPA_PARAM_ROUTE_save, Value::Bool(true)),
        ],
    })
}

/// `n` channel volumes from `v`: as they are when the counts match, else their mean.
fn fit(v: &[f32], n: usize) -> Vec<f32> {
    if v.len() == n || v.is_empty() {
        return v.to_vec();
    }
    vec![v.iter().sum::<f32>() / v.len() as f32; n]
}

fn close(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
}

/// The volume and mute last seen on, or written to, one side of the mirror.
type Level = (Vec<f32>, bool);

/// Keeps AudioCurve's sink and the device it plays to showing the same volume.
#[derive(Default)]
struct Mirror {
    /// The device and profile device mirrored.
    key: Option<(u32, i32)>,
    /// Each side's last value seen or written.
    sink: Option<Level>,
    device: Option<Level>,
    /// A write not yet seen back. Until it is (or `ECHO_WAIT` passed), that side's other
    /// values are older events and are not mirrored.
    sink_pending: Option<(Level, Instant)>,
    device_pending: Option<(Level, Instant)>,
}

/// How long a write's echo is waited for.
const ECHO_WAIT: Duration = Duration::from_millis(500);

fn same(a: &Level, b: &Level) -> bool {
    close(&a.0, &b.0) && a.1 == b.1
}

/// Settles a side's pending write against its value now; true while it is still pending.
fn pending(
    p: &mut Option<(Level, Instant)>,
    last: &mut Option<Level>,
    now: &Level,
    at: Instant,
) -> bool {
    match p {
        Some((want, _)) if same(want, now) => {
            *p = None;
            *last = Some(now.clone());
            false
        }
        Some((_, until)) if at < *until => true,
        _ => {
            *p = None;
            false
        }
    }
}

impl Shared {
    fn set_route_volume(
        &self,
        device_id: u32,
        index: i32,
        device: i32,
        volumes: &[f32],
        mute: Option<bool>,
    ) {
        let objects = self.objects.borrow();
        let Some((d, _)) = objects.devices.get(&device_id) else {
            return;
        };
        let pod = route_volume_pod(index, device, volumes, mute);
        if let Some(pod) = Pod::from_bytes(&pod) {
            d.set_param(spa::param::ParamType::Route, 0, pod);
        }
    }

    fn set_sink_props(&self, volumes: &[f32], mute: bool) {
        self.owner.borrow().set_sink_volume(volumes, mute);
    }

    /// While AudioCurve's sink is owned: a volume or mute change on it (the desktop's slider,
    /// the media keys) goes to the device, and the device's own changes show on the sink. The
    /// sink's samples always pass at unity. Each side's last value is remembered, so the echo
    /// of a write is not mirrored back.
    fn mirror(&self) {
        let graph = self.graph();
        let owner = self.owner.borrow();
        let target = owner
            .owns_sink()
            .then(|| owner.playing_to())
            .flatten()
            .and_then(|uid| sink_for_uid(&graph, &uid))
            .and_then(|name| graph.sinks.iter().find(|s| s.name == name).cloned());
        drop(owner);
        let mut m = self.mirror.borrow_mut();
        let found = target.and_then(|sink| {
            let device = graph.devices.get(&sink.device_id?)?;
            let route = device
                .output_routes
                .iter()
                .find(|r| Some(r.device) == sink.profile_device)?;
            Some((device.id, route.clone()))
        });
        let (Some((device_id, route)), Some(sv)) = (found, graph.sink_volume.clone()) else {
            *m = Mirror::default();
            return;
        };
        if m.key != Some((device_id, route.device)) {
            *m = Mirror {
                key: Some((device_id, route.device)),
                ..Mirror::default()
            };
        }
        let sink_now: Level = (sv.volumes.clone(), sv.mute);
        let device_now: Level = (route.volumes.clone(), route.mute);
        let at = Instant::now();
        let m = &mut *m;
        let sink_busy = pending(&mut m.sink_pending, &mut m.sink, &sink_now, at);
        let device_busy = pending(&mut m.device_pending, &mut m.device, &device_now, at);
        let soft_off = sv.soft_mute || !sv.soft_volumes.iter().all(|v| (v - 1.0).abs() < 1e-3);
        if !sink_busy && m.sink.as_ref().is_some_and(|l| !same(l, &sink_now)) {
            // The desktop changed AudioCurve's volume: it is the device's.
            let volumes = fit(&sink_now.0, route.volumes.len());
            self.set_route_volume(
                device_id,
                route.index,
                route.device,
                &volumes,
                Some(sink_now.1),
            );
            m.device_pending = Some(((volumes, sink_now.1), at + ECHO_WAIT));
            self.set_sink_props(&sink_now.0, sink_now.1);
            m.sink_pending = Some((sink_now.clone(), at + ECHO_WAIT));
            m.sink = Some(sink_now);
        } else if !device_busy && !m.device.as_ref().is_some_and(|l| same(l, &device_now)) {
            // The device changed (or this is the first look): show it on AudioCurve's sink.
            let volumes = fit(&device_now.0, sv.volumes.len());
            self.set_sink_props(&volumes, device_now.1);
            m.sink_pending = Some(((volumes.clone(), device_now.1), at + ECHO_WAIT));
            m.sink = Some((volumes, device_now.1));
            m.device = Some(device_now);
        } else if !sink_busy && soft_off {
            self.set_sink_props(&sink_now.0, sink_now.1);
            m.sink_pending = Some((sink_now.clone(), at + ECHO_WAIT));
        }
    }
}

fn metadata_listener(metadata: &Metadata, shared: Weak<Shared>) -> MetadataListener {
    metadata
        .add_listener_local()
        .property(move |subject, key, _type, value| {
            let Some(shared) = shared.upgrade() else {
                return 0;
            };
            if subject != 0 {
                return 0;
            }
            let name = value.and_then(json_name);
            shared.update(|g| match key {
                Some("default.audio.sink") => g.default_sink = name,
                Some("default.configured.audio.sink") => g.configured_sink = name,
                None => {
                    g.default_sink = None;
                    g.configured_sink = None;
                }
                _ => {}
            });
            if key == Some("default.configured.audio.sink") {
                let configured = shared.graph().configured_sink;
                shared.owner.borrow_mut().configured_changed(
                    configured.as_deref(),
                    &shared.graph(),
                    &*shared,
                );
            }
            0
        })
        .register()
}

/// The `name` of a default metadata value, `{"name": "alsa_output…"}`.
fn json_name(value: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(value)
        .ok()?
        .get("name")?
        .as_str()
        .map(str::to_owned)
}
