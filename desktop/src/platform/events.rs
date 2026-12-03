//! Platform events queued from any thread, and the waker that tells the UI about them.

use std::sync::{Arc, Mutex};

use super::PlatformEvent;

pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Platform events queued from any thread; `push` wakes the UI.
#[derive(Clone)]
pub struct EventQueue {
    events: Arc<Mutex<Vec<PlatformEvent>>>,
    waker: Waker,
}

impl EventQueue {
    pub fn new(waker: Waker) -> Self {
        EventQueue {
            events: Arc::default(),
            waker,
        }
    }

    pub fn push(&self, e: PlatformEvent) {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(e);
        (self.waker)();
    }

    /// The waker `push` calls.
    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    pub fn drain(&self) -> Vec<PlatformEvent> {
        std::mem::take(&mut *self.events.lock().unwrap_or_else(|e| e.into_inner()))
    }
}
