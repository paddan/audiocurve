//! The hearing test's tone on Linux: core's `ToneSynth` on its own stream, `audiocurve-tone`,
//! pinned to the device's sink, so it never goes through AudioCurve's sink (and its curve).
//! The UI hands tones to the data thread through a lock-free ring.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use audiocurve_core::profile::Ear;
use audiocurve_core::tone::ToneSynth;
use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::spa::pod::Pod;
use pw::stream::{StreamFlags, StreamListener, StreamRc, StreamState};
use rtrb::{Consumer, Producer, RingBuffer};

use super::audio::sink_for_uid;
use super::pw::{Cmd, Graph, Pw};
use super::sink::{RATE, format_pod};
use crate::platform::TestTone;
use crate::platform::output_identity::output_rate;
use crate::platform::tone_guard::{check_channels, sanitize};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToneCmd {
    Tone {
        /// Counts up from 1; `ToneState::finished` tells when it has been rendered.
        id: u64,
        ear: Ear,
        frequency_hz: f64,
        level_dbfs: Option<f64>,
    },
    Silence,
}

/// Set on the PipeWire and data threads, read by the UI.
#[derive(Debug, Default)]
pub struct ToneState {
    /// The stream is Streaming. (Paused, it exists but plays nothing.)
    streaming: AtomicBool,
    /// The data thread has written a cycle.
    started: AtomicBool,
    /// The last tone rendered to its end.
    finished: AtomicU64,
}

/// How long `start` waits for the stream to run and write its first cycle.
const START_WAIT: Duration = Duration::from_secs(2);
/// Frames per synth call; the scratch buffers live on the data thread's stack.
const CHUNK: usize = 256;
/// Frames written per cycle (the stream's adapter keeps what a cycle does not use).
const FRAMES: usize = 512;

struct Running {
    commands: Producer<ToneCmd>,
    state: Arc<ToneState>,
    /// The last tone asked for, also when it did not fit in the ring.
    requested: u64,
}

pub struct LinuxTestTone {
    pw: Arc<Pw>,
    running: Option<Running>,
}

impl LinuxTestTone {
    pub fn new(pw: Arc<Pw>) -> LinuxTestTone {
        LinuxTestTone { pw, running: None }
    }
}

fn sink_channels(graph: &Graph, name: &str) -> u32 {
    let sink = graph.sinks.iter().find(|s| s.name == name);
    sink.map_or(0, |s| s.channels)
}

impl TestTone for LinuxTestTone {
    fn start(&mut self, uid: &str) -> Result<(), String> {
        self.stop();
        let target =
            sink_for_uid(&self.pw.graph(), uid).ok_or_else(|| format!("output {uid} not found"))?;
        let (commands, consumer) = RingBuffer::<ToneCmd>::new(16);
        let state = Arc::new(ToneState::default());
        self.pw.send(Cmd::StartTone {
            target: target.clone(),
            commands: consumer,
            state: state.clone(),
        });
        let started = Instant::now();
        while !(state.streaming.load(Ordering::Acquire) && state.started.load(Ordering::Acquire)) {
            if started.elapsed() > START_WAIT {
                self.pw.send(Cmd::StopTone);
                return Err(format!("the tone stream to {uid} did not start"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // Not before: an output has no channels until it is set up, and a playing one is.
        let channels = sink_channels(&self.pw.graph(), &target);
        if let Err(e) = check_channels(channels) {
            self.pw.send(Cmd::StopTone);
            return Err(e);
        }
        self.running = Some(Running {
            commands,
            state,
            requested: 0,
        });
        Ok(())
    }

    /// Plays one pulsed tone (`ToneSynth::DURATION`); `None` is a silent catch trial. A tone
    /// already playing is replaced. Ignored while the generator is not running.
    fn play(&mut self, ear: Ear, frequency_hz: f64, level_dbfs: Option<f64>) {
        let Some(running) = self.running.as_mut() else {
            eprintln!("AudioCurve: tone requested while the generator is not running");
            return;
        };
        let (frequency_hz, level_dbfs) = sanitize(frequency_hz, level_dbfs);
        running.requested += 1;
        if running
            .commands
            .push(ToneCmd::Tone {
                id: running.requested,
                ear,
                frequency_hz,
                level_dbfs,
            })
            .is_err()
        {
            eprintln!("AudioCurve: the tone's command ring is full");
        }
    }

    fn is_tone_finished(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.state.finished.load(Ordering::Acquire) == r.requested)
    }

    fn is_playing(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.state.streaming.load(Ordering::Acquire))
    }

    fn stop(&mut self) {
        if let Some(mut running) = self.running.take() {
            let _ = running.commands.push(ToneCmd::Silence);
            self.pw.send(Cmd::StopTone);
        }
    }

    /// The output's own rate, which the hearing test checks: a Bluetooth headset in its call
    /// profile runs at 8 or 16 kHz and cannot play the high test tones. (The tone stream
    /// itself always runs at `RATE`; PipeWire resamples it to the device.) 0 for an output
    /// that is not there.
    fn sample_rate(&self, uid: &str) -> f64 {
        let graph = self.pw.graph();
        sink_for_uid(&graph, uid)
            .and_then(|name| graph.sinks.into_iter().find(|s| s.name == name))
            .map_or(0.0, |s| output_rate(s.rate, s.bluez_codec.as_deref()))
    }
}

impl Drop for LinuxTestTone {
    fn drop(&mut self) {
        self.stop();
    }
}

struct ToneData {
    commands: Consumer<ToneCmd>,
    synth: ToneSynth,
    /// The tone the synth is on, until it has been rendered to its end.
    playing: Option<u64>,
    state: Arc<ToneState>,
}

impl ToneData {
    /// Data thread: applies the newest command, then renders the synth, interleaved.
    fn process(&mut self, s: &pw::stream::Stream) {
        super::mark_data_thread();
        while let Ok(c) = self.commands.pop() {
            match c {
                ToneCmd::Tone {
                    id,
                    ear,
                    frequency_hz,
                    level_dbfs,
                } => {
                    self.synth.start(ear, frequency_hz, level_dbfs);
                    self.playing = Some(id);
                }
                ToneCmd::Silence => {
                    self.synth = ToneSynth::new(f64::from(RATE));
                    self.playing = None;
                }
            }
        }
        let Some(mut b) = s.dequeue_buffer() else {
            return;
        };
        let d = &mut b.datas_mut()[0];
        let Some(bytes) = d.data() else {
            return;
        };
        let frames = (bytes.len() / 8).min(FRAMES);
        let synth = &mut self.synth;
        let rendered = catch_unwind(AssertUnwindSafe(|| {
            let (mut l, mut r) = ([0f32; CHUNK], [0f32; CHUNK]);
            let mut at = 0;
            while at < frames {
                let n = CHUNK.min(frames - at);
                synth.render(&mut l[..n], &mut r[..n]);
                for i in 0..n {
                    // Last guard: never pass on a non-finite sample.
                    let (a, c) = (l[i], r[i]);
                    let a = if a.is_finite() { a } else { 0.0 };
                    let c = if c.is_finite() { c } else { 0.0 };
                    let f = (at + i) * 8;
                    bytes[f..f + 4].copy_from_slice(&a.to_le_bytes());
                    bytes[f + 4..f + 8].copy_from_slice(&c.to_le_bytes());
                }
                at += n;
            }
        }));
        if rendered.is_err() {
            bytes[..frames * 8].fill(0);
        }
        let c = d.chunk_mut();
        *c.offset_mut() = 0;
        *c.stride_mut() = 8;
        *c.size_mut() = (frames * 8) as _;
        self.state.started.store(true, Ordering::Release);
        if self.synth.is_finished()
            && let Some(id) = self.playing.take()
        {
            self.state.finished.store(id, Ordering::Release);
        }
    }
}

/// The tone's stream, owned on the PipeWire thread.
pub struct ToneStream {
    stream: StreamRc,
    _listener: StreamListener<ToneData>,
    state: Arc<ToneState>,
}

impl Drop for ToneStream {
    fn drop(&mut self) {
        self.state.streaming.store(false, Ordering::Release);
        let _ = self.stream.disconnect();
    }
}

/// Creates the tone stream to the device sink `target` (PipeWire thread).
pub fn start_tone(
    core: &pw::core::CoreRc,
    target: &str,
    commands: Consumer<ToneCmd>,
    state: Arc<ToneState>,
) -> Result<ToneStream, String> {
    let stream = StreamRc::new(
        core.clone(),
        "audiocurve-tone",
        properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Playback",
            *pw::keys::NODE_NAME => "audiocurve-tone",
            *pw::keys::NODE_DESCRIPTION => "AudioCurve hearing test",
            "target.object" => target,
            "node.dont-reconnect" => "true",
            // Left is left: no up- or downmix between the synth and the device.
            "stream.dont-remix" => "true",
        },
    )
    .map_err(|e| e.to_string())?;
    let data = ToneData {
        commands,
        synth: ToneSynth::new(f64::from(RATE)),
        playing: None,
        state: state.clone(),
    };
    let flag = state.clone();
    let listener = stream
        .add_local_listener_with_user_data(data)
        .process(|s, d| d.process(s))
        // On the PipeWire thread; it must not touch the data thread's `ToneData`.
        .state_changed(move |_, _, _, new| {
            let streaming = matches!(new, StreamState::Streaming);
            flag.streaming.store(streaming, Ordering::Release);
        })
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
    Ok(ToneStream {
        stream,
        _listener: listener,
        state,
    })
}
