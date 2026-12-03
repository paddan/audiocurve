//! One AudioCurve per session: the first run owns the D-Bus name `se.lindefors.audiocurve`; a
//! later start (the application menu, a terminal) asks it to show its window and exits.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use zbus::blocking::{Connection, connection};
use zbus::fdo::{RequestNameFlags, RequestNameReply};

use crate::platform::events::Waker;

pub const NAME: &str = "se.lindefors.audiocurve";
pub const PATH: &str = "/se/lindefors/audiocurve";

struct Service {
    asked: Arc<AtomicBool>,
    waker: Waker,
}

#[zbus::interface(name = "se.lindefors.audiocurve")]
impl Service {
    /// Another start asks this one to show its window.
    fn show(&self) {
        self.asked.store(true, Ordering::Release);
        (self.waker)();
    }
}

/// Show requests from later starts. Holds the bus connection that owns the name.
#[derive(Clone)]
pub struct ShowRequests {
    asked: Arc<AtomicBool>,
    _connection: Option<Arc<Connection>>,
}

impl ShowRequests {
    /// A `Show` arrived since the last call.
    pub fn take(&self) -> bool {
        self.asked.swap(false, Ordering::AcqRel)
    }
}

pub enum Instance {
    First(ShowRequests),
    /// Another AudioCurve runs and was asked to show itself: exit.
    Other,
}

/// Claims the session's AudioCurve name. Without a session bus there is nothing to claim, and
/// this run goes ahead as the first.
pub fn claim(waker: Waker) -> Instance {
    let asked = Arc::new(AtomicBool::new(false));
    let alone = |asked: Arc<AtomicBool>| {
        Instance::First(ShowRequests {
            asked,
            _connection: None,
        })
    };
    let service = Service {
        asked: asked.clone(),
        waker,
    };
    let connection = connection::Builder::session()
        .and_then(|b| b.serve_at(PATH, service))
        .and_then(|b| b.build());
    let connection = match connection {
        Ok(c) => c,
        Err(e) => {
            eprintln!("AudioCurve: no session bus, so no single instance: {e}");
            return alone(asked);
        }
    };
    match connection.request_name_with_flags(NAME, RequestNameFlags::DoNotQueue.into()) {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {
            Instance::First(ShowRequests {
                asked,
                _connection: Some(Arc::new(connection)),
            })
        }
        Ok(_) | Err(zbus::Error::NameTaken) => {
            if let Err(e) = connection.call_method(Some(NAME), PATH, Some(NAME), "Show", &()) {
                eprintln!("AudioCurve: the running AudioCurve did not answer: {e}");
            }
            Instance::Other
        }
        Err(e) => {
            eprintln!("AudioCurve: could not claim {NAME}: {e}");
            alone(asked)
        }
    }
}
