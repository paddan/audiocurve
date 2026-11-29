//! The tray icon on Linux: a StatusNotifierItem through `ksni`, shown by KDE and by GNOME with
//! the AppIndicator extension. Hosts that show the menu on every click (AppIndicator) never
//! send `Activate`; "Open AudioCurve…" in the menu opens the window there.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, StandardItem, SubMenu};

use super::icons::pixmap;
use crate::model::menu::{MenuAction, MenuItem};
use crate::platform::events::Waker;
use crate::platform::{Tray, TrayIconState};

/// What the ksni service thread and the app share.
struct Shared {
    actions: Mutex<Vec<MenuAction>>,
    available: AtomicBool,
    waker: Waker,
}

impl Shared {
    fn set_available(&self, on: bool) {
        if self.available.swap(on, Ordering::AcqRel) != on {
            (self.waker)();
        }
    }
}

struct Item {
    shared: Arc<Shared>,
    items: Vec<MenuItem>,
    icon: TrayIconState,
    visible: bool,
}

/// ksni reads `_` as a mnemonic marker.
fn label(s: &str) -> String {
    s.replace('_', "__")
}

fn push(t: &mut Item, a: &MenuAction) {
    t.shared
        .actions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(a.clone());
    (t.shared.waker)();
}

fn menu(items: &[MenuItem]) -> Vec<ksni::MenuItem<Item>> {
    items
        .iter()
        .map(|i| match i {
            MenuItem::Check {
                title,
                checked,
                enabled,
                action,
            } => {
                let a = action.clone();
                CheckmarkItem {
                    label: label(title),
                    checked: *checked,
                    enabled: *enabled,
                    activate: Box::new(move |t: &mut Item| push(t, &a)),
                    ..Default::default()
                }
                .into()
            }
            MenuItem::Action { title, action } => {
                let a = action.clone();
                StandardItem {
                    label: label(title),
                    activate: Box::new(move |t: &mut Item| push(t, &a)),
                    ..Default::default()
                }
                .into()
            }
            MenuItem::Text(t) | MenuItem::Header(t) => StandardItem {
                label: label(t),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Submenu { title, items } => SubMenu {
                label: label(title),
                submenu: menu(items),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator => ksni::MenuItem::Separator,
        })
        .collect()
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "audiocurve".into()
    }

    fn title(&self) -> String {
        "AudioCurve".into()
    }

    fn status(&self) -> ksni::Status {
        if self.visible {
            ksni::Status::Active
        } else {
            ksni::Status::Passive
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        [22, 44]
            .into_iter()
            .map(|n| ksni::Icon {
                width: n as i32,
                height: n as i32,
                data: pixmap(self.icon, n),
            })
            .collect()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        push(self, &MenuAction::OpenWindow);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        menu(&self.items)
    }

    fn watcher_online(&self) {
        self.shared.set_available(true);
    }

    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        self.shared.set_available(false);
        // Keep the service: the icon comes back when a host does.
        true
    }
}

/// The item's menu, icon and visibility, kept here so a service spawned late starts with them.
#[derive(Clone)]
struct State {
    items: Vec<MenuItem>,
    icon: TrayIconState,
    visible: bool,
}

pub struct LinuxTray {
    shared: Arc<Shared>,
    latest: Arc<Mutex<State>>,
    handle: Arc<Mutex<Option<Handle<Item>>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl LinuxTray {
    /// Starts the StatusNotifier service. Without a session bus there is no tray; with no
    /// watcher yet, the service waits for one and `is_available` turns true when it comes.
    pub fn new(waker: Waker) -> LinuxTray {
        LinuxTray::with_delay(waker, Duration::ZERO)
    }

    /// As `new`, with the service started `delay` late, on a thread of its own. At login,
    /// GNOME's AppIndicator extension loses an icon registered before it is ready, and
    /// registering again does not bring it back.
    pub fn with_delay(waker: Waker, delay: Duration) -> LinuxTray {
        let shared = Arc::new(Shared {
            actions: Mutex::default(),
            // Available unless registering fails (ksni then calls `watcher_offline` during
            // the spawn); a watcher that comes later calls `watcher_online`.
            available: AtomicBool::new(true),
            waker,
        });
        let latest = Arc::new(Mutex::new(State {
            items: Vec::new(),
            icon: TrayIconState::Inactive,
            visible: true,
        }));
        let handle: Arc<Mutex<Option<Handle<Item>>>> = Arc::default();
        let spawn = {
            let (shared, latest, handle) = (shared.clone(), latest.clone(), handle.clone());
            move || {
                // The handle's lock first, as `apply` takes them: no change is missed.
                let mut h = lock(&handle);
                let state = lock(&latest).clone();
                let item = Item {
                    shared: shared.clone(),
                    items: state.items,
                    icon: state.icon,
                    visible: state.visible,
                };
                *h = item.assume_sni_available(true).spawn().ok();
                if h.is_none() {
                    shared.set_available(false);
                }
            }
        };
        if delay.is_zero() {
            spawn();
        } else if let Err(e) = std::thread::Builder::new()
            .name("audiocurve-tray".into())
            .spawn(move || {
                std::thread::sleep(delay);
                spawn();
            })
        {
            eprintln!("AudioCurve: no tray: {e}");
        }
        LinuxTray {
            shared,
            latest,
            handle,
        }
    }

    fn apply(&self, change: impl Fn(&mut Vec<MenuItem>, &mut TrayIconState, &mut bool)) {
        let h = lock(&self.handle);
        {
            let mut s = lock(&self.latest);
            let s = &mut *s;
            change(&mut s.items, &mut s.icon, &mut s.visible);
        }
        if let Some(h) = h.as_ref() {
            h.update(|t| change(&mut t.items, &mut t.icon, &mut t.visible));
        }
    }
}

impl Tray for LinuxTray {
    fn set_menu(&mut self, items: &[MenuItem]) {
        self.apply(|i, _, _| *i = items.to_vec());
    }

    /// Hidden is `Passive`: hosts drop the icon, and the service stays to come back.
    fn set_visible(&mut self, visible: bool) {
        self.apply(|_, _, v| *v = visible);
    }

    fn set_icon(&mut self, icon: TrayIconState) {
        self.apply(|_, i, _| *i = icon);
    }

    fn poll_actions(&mut self) -> Vec<MenuAction> {
        std::mem::take(&mut *lock(&self.shared.actions))
    }

    /// No D-Bus call: the service thread keeps the flag.
    fn is_available(&self) -> bool {
        self.shared.available.load(Ordering::Acquire)
    }
}

impl Drop for LinuxTray {
    fn drop(&mut self) {
        if let Some(h) = lock(&self.handle).take() {
            h.shutdown().wait();
        }
    }
}
