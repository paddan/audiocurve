//! Auto level (Swift `PluginViewModel.startAutoLevel`): reads the meters every 50 ms for 60
//! blocks (3 s) and derives the output gain from them. Only readings of new sound count, all from
//! one engine with one set of params; otherwise the measurement ends without a result. Time is
//! passed in by the caller.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::engine::Engine;
use crate::model::levels::Levels;
use audiocurve_core::auto_level::{AutoLevelMeasurement, AutoLevelResult};
use audiocurve_dsp::Params;

pub const BLOCKS: u32 = 60;
pub const BLOCK_INTERVAL: Duration = Duration::from_millis(50);
/// The measurement ends when no new sound has come for this long.
const MAX_STALL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoLevelUi {
    Idle,
    /// Blocks still to read.
    Measuring {
        remaining: u32,
    },
    /// The output gain that was set, in dB.
    Done(f64),
    TooQuiet,
}

/// What is being measured.
struct Source {
    engine: Arc<Engine>,
    params: Params,
    /// `Engine::frames_processed` at the last reading, and when that was.
    frames: u64,
    read_at: Instant,
}

pub(crate) struct AutoLevel {
    pub ui: AutoLevelUi,
    measurement: AutoLevelMeasurement,
    /// None while no measurement runs.
    source: Option<Source>,
    next_at: Instant,
}

impl AutoLevel {
    pub fn new(now: Instant) -> AutoLevel {
        AutoLevel {
            ui: AutoLevelUi::Idle,
            measurement: AutoLevelMeasurement::default(),
            source: None,
            next_at: now,
        }
    }

    pub fn is_measuring(&self) -> bool {
        self.source.is_some()
    }

    pub fn start(&mut self, now: Instant, engine: Arc<Engine>, params: Params) {
        if self.is_measuring() {
            return;
        }
        self.source = Some(Source {
            frames: engine.frames_processed(),
            engine,
            params,
            read_at: now,
        });
        self.measurement = AutoLevelMeasurement::default();
        self.ui = AutoLevelUi::Measuring { remaining: BLOCKS };
        self.next_at = now;
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.is_measuring().then_some(self.next_at)
    }

    /// Reads one block when it is due. After the last block, returns the gain to set (rounded
    /// to 0.1 dB), or None when the input was too quiet. `engine` and `params` are the ones in
    /// use now: when they are not those of the start, the measurement ends.
    pub fn sample(
        &mut self,
        now: Instant,
        engine: &Arc<Engine>,
        params: &Params,
        levels: &Levels,
        route_running: bool,
    ) -> Option<f64> {
        let source = self.source.as_mut()?;
        if !Arc::ptr_eq(&source.engine, engine) || source.params != *params {
            self.end(AutoLevelUi::Idle);
            return None;
        }
        if now < self.next_at {
            return None;
        }
        self.next_at = now + BLOCK_INTERVAL;
        let frames = engine.frames_processed();
        if frames == source.frames {
            if now.saturating_duration_since(source.read_at) >= MAX_STALL {
                // A running route is not called while nothing plays, on some systems.
                self.end(if route_running {
                    AutoLevelUi::TooQuiet
                } else {
                    AutoLevelUi::Idle
                });
            }
            return None;
        }
        source.frames = frames;
        source.read_at = now;
        self.measurement.add(&engine.meters());
        let AutoLevelUi::Measuring { remaining } = self.ui else {
            return None;
        };
        if remaining > 1 {
            self.ui = AutoLevelUi::Measuring {
                remaining: remaining - 1,
            };
            return None;
        }
        match self
            .measurement
            .result(levels.output_gain_db, levels.mpo_dbfs)
        {
            AutoLevelResult::TooQuiet => {
                self.end(AutoLevelUi::TooQuiet);
                None
            }
            AutoLevelResult::Gain(g) => {
                let rounded = (g * 10.0).round() / 10.0;
                self.end(AutoLevelUi::Done(rounded));
                Some(rounded)
            }
        }
    }

    fn end(&mut self, ui: AutoLevelUi) {
        self.source = None;
        self.ui = ui;
    }
}
