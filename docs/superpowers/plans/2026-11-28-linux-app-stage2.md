# Linux app, stage 2: the Linux platform — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Linux build of AudioCurve that processes all system audio through PipeWire, with the hearing test, profiles per output, the tray icon with the window as fallback, launch at login and a single instance.

**Architecture:**
- `desktop/src/platform/linux/` implements the six platform traits. A PipeWire thread owns the graph view and the streams. AudioCurve's virtual sink lives as long as processing runs, and each route build only (re)connects the output stream to a device.
- Decisions that need no PipeWire (output identity, autostart file, the hidden-loop steps) are pure, platform-independent modules tested on the Mac and in CI.
- On Linux, `main.rs` owns the `AppModel` and runs eframe with `run_and_return`. Closing the window ends the run, a windowless loop keeps ticking the model, and a show request starts a new run.

**Tech Stack:** Rust 2024, `pipewire` 0.10 (pipewire-rs), `rtrb` 0.4, `ksni` 0.3 (blocking), `zbus` 5 (blocking), `signal-hook` 0.3, eframe 0.37.

**Spec:** `docs/superpowers/specs/2026-11-28-linux-app-design.md`. Also read `docs/superpowers/specs/2026-11-28-linux-spike-findings.md`, whose recommendations this plan adopts.

Stage 1 (`docs/superpowers/plans/2026-11-28-linux-app-stage1.md`) is done. It provides:
- `Tray::is_available`, `AppModel::tray_available`, `AppModel::tray_shown`;
- `Platform.wording` and `Wording::Linux`;
- `platform::sink_policy::{fallback_output(ours, remembered, sinks), on_default_changed, startup_restore, Sink, DefaultChange}`;
- the Inter font and the Linux CI job.

## Global Constraints

- No Linux code in `desktop/src/model/` or `desktop/src/ui/`. macOS behaves exactly as before, and `make test` passes on the Mac after every task.
- All Linux code goes in `desktop/src/platform/linux/` behind `#[cfg(target_os = "linux")]`, or in `main.rs`'s `linux` module. Linux-only dependencies go under `[target.'cfg(target_os = "linux")'.dependencies]`.
- **Never leave the user without sound.** Every way out of processing restores the configured default output: Off, quit, SIGTERM/SIGINT/SIGHUP, panic, and the death latch. An unclean exit is repaired at the next start from the journal.
- **The hearing test's volume is always restored**, through the model's existing restore journal.
- The data thread neither allocates nor locks. The route runs at no less than 256 frames per buffer.
- Output uid: `"{device.name}#{route.name}"`, or `"{device.name}"` for Bluetooth (`device.api = bluez5`) and for devices without an output route. Node ids and `node.name` are never stored.
- AudioCurve's sink: `node.name = audiocurve`, description `AudioCurve`, `media.class = Audio/Sink`, stereo F32LE. The output stream uses `node.name = audiocurve-out`, `target.object = <device sink node.name>`, `node.dont-reconnect = true`.
- The journal for the configured default is the file `$XDG_STATE_HOME/audiocurve/default-sink` (fallback `~/.local/state/audiocurve/default-sink`). It holds the previous configured sink's `node.name`.
- Autostart is `$XDG_CONFIG_HOME/autostart/audiocurve.desktop` (fallback `~/.config/autostart/`), with `Exec=<binary> --login-item`.
- Single-instance D-Bus name: `se.lindefors.audiocurve`, object `/se/lindefors/audiocurve`, method `Show`.
- Hardware tests are `desktop/tests/linux_*.rs` with `#![cfg(target_os = "linux")]`. They run only with `AUDIOCURVE_HW_TESTS=1`, never in CI, and restore the default output and every volume before they return.
- Build and test on the Linux VM: `rsync` the tree to `patrik@192.168.64.2:projects/audiocurve-wt/`, then `cargo test` there. Cargo runs with `jobs = 2`. GUI checks need the user watching the screen, one scenario at a time.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

- **The app is killed (SIGKILL, OOM) while processing.** At the next start, the user's configured default output is restored from the journal before anything else, not left pointing at the vanished "AudioCurve". Test in Task 3.
- **Logout or `kill` (SIGTERM) while processing.** The configured default is back on the real device before the process ends. Test in Task 7.
- **Bluetooth headphones switch from A2DP to HFP** (a call app grabs the mic). It stays the same output with the same profile and does not count as an output change. Test in Task 2.
- **The user mutes or changes the volume with media keys while AudioCurve's sink is the default.** The real device mutes or changes, and the kernel's input stays at unity. Test in Task 4.
- **The window is closed on Wayland, then AudioCurve is started again from the application menu.** The running instance shows its window, and no second instance starts processing. Test in Task 7.

---

### Task 1: The PipeWire thread and the graph view

**Files:**
- Create: `desktop/src/platform/events.rs`, moving `Waker` and `EventQueue` out of `platform/macos/audio.rs`. `macos` re-imports them from here, with no behaviour change.
- Create: `desktop/src/platform/linux/mod.rs`, `desktop/src/platform/linux/pw.rs`
- Modify: `desktop/src/platform/mod.rs` (`pub mod events;`, `#[cfg(target_os = "linux")] pub mod linux;`), `desktop/Cargo.toml` (Linux deps: `pipewire = "0.10"`, `rtrb = "0.4"`)
- Modify: `.github/workflows/ci.yml` (add `libpipewire-0.3-dev clang` to the apt packages)
- Test: `desktop/tests/linux_pw.rs`

**Interfaces:**
- Produces in `platform::linux::pw`:
  - `pub struct Pw` is the handle to a thread running a PipeWire `MainLoop`. `Pw::start(events: EventQueue) -> Result<Pw, String>` starts it.
  - `pub fn graph(&self) -> Graph` returns a snapshot.
  - `pub fn send(&self, cmd: Cmd)` sends a command over a `pipewire::channel`.
  - `#[derive(Clone, Debug, Default)] pub struct Graph { pub sinks: Vec<SinkNode>, pub devices: BTreeMap<u32, DeviceInfo>, pub default_sink: Option<String>, pub configured_sink: Option<String>, pub streams_running: Vec<StreamNode> }`
  - `pub struct SinkNode { pub id: u32, pub name: String, pub description: String, pub device_id: Option<u32>, pub profile_device: Option<i32>, pub priority: i64 }`
  - `pub struct DeviceInfo { pub id: u32, pub name: String, pub description: String, pub api: String, pub output_routes: Vec<RouteInfo> }`
  - `pub struct RouteInfo { pub index: i32, pub device: i32, pub name: String, pub description: String, pub volumes: Vec<f32>, pub mute: bool }`, where `volumes` is linear, already cube-rooted from `channelVolumes`.
  - `pub struct StreamNode { pub id: u32, pub app_name: String, pub node_name: String }`
  - `pub enum Cmd`: its variants are added by later tasks. Start with `Quit` only.
- `PlatformEvent::OutputsChanged` is pushed when sinks or devices appear or go, or when `default_sink` changes.

- [ ] **Step 1: Write the failing hardware tests** in `desktop/tests/linux_pw.rs`. Both are gated on `AUDIOCURVE_HW_TESTS=1`:
  - `sees_the_sinks_devices_and_default`: Start `Pw`, then within 2 s `graph().sinks` is non-empty. `default_sink` names one of the sinks, and every sink with a `device_id` has its device in `devices` with at least one output route.
  - `a_new_sink_sends_outputs_changed`: Start `pw-loopback --capture-props='media.class=Audio/Sink node.name=ac-test-sink'` as a child. Within 2 s a `PlatformEvent::OutputsChanged` is polled and the sink is in `graph()`. Kill the child, and within 2 s the sink is gone.
- [ ] **Step 2: Run them on the VM.** Run: `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_pw`. Expected: FAIL (no `platform::linux`).
- [ ] **Step 3: Implement `Pw`.**
  - Use a registry listener for `Node` (`media.class` `Audio/Sink` and `Stream/Output/Audio`), `Device` (`media.class = Audio/Device`, subscribe to `Route` params) and `Metadata` (`metadata.name = default`; keys `default.audio.sink` and `default.configured.audio.sink`, whose JSON `{"name": …}` is parsed with `serde_json`).
  - Keep `Graph` in an `Arc<Mutex<_>>` that is written only on the PipeWire thread, outside the data path.
- [ ] **Step 4: Run the tests on the VM, then `cd desktop && cargo test` on the Mac.** Expected: PASS on both. The `macos_*` tests still pass after the `events` move.
- [ ] **Step 5: Commit**: `feat(linux): PipeWire thread with a graph view of sinks, devices and the default`

### Task 2: Output identity and `LinuxAudio` outputs

**Files:**
- Create: `desktop/src/platform/output_identity.rs`. It has no `cfg`, so it is tested everywhere. Add `pub mod output_identity;` to `platform/mod.rs`.
- Create: `desktop/src/platform/linux/audio.rs` (`LinuxAudio`)
- Test: `desktop/tests/output_identity.rs`, `desktop/tests/linux_audio.rs`

**Interfaces:**
- Consumes: `Pw`, `Graph`, `SinkNode`, `DeviceInfo`, `RouteInfo` (Task 1).
- Produces in `output_identity`:
  - `pub struct DeviceRef<'a> { pub name: &'a str, pub description: &'a str, pub api: &'a str }`
  - `pub struct RouteRef<'a> { pub name: &'a str, pub description: &'a str }`
  - `pub fn output_uid(dev: &DeviceRef, route: Option<&RouteRef>) -> String`
  - `pub fn output_name(dev: &DeviceRef, route: Option<&RouteRef>, output_routes: usize) -> String`, which returns the route description when the device has more than one output route, otherwise the device description.
- Produces in `linux::audio`:
  - `pub struct LinuxAudio`, with `LinuxAudio::new(pw: Arc<Pw>, events: EventQueue) -> LinuxAudio`.
  - It implements `Audio`. `outputs()` lists every real sink, excluding `audiocurve`, as an `OutputDevice { uid, name }`, sorted by name. `current_output()` comes from the route owner (Task 3) while a route runs, and otherwise from the sink that `default_sink` names.
  - `pub fn sink_for_uid(graph: &Graph, uid: &str) -> Option<String>` returns the `node.name` of the sink to play to for an output uid. Tasks 3–5 use it.

- [ ] **Step 1: Write the failing tests** in `desktop/tests/output_identity.rs`:

```rust
use audiocurve_app::platform::output_identity::*;

const CARD: DeviceRef = DeviceRef { name: "alsa_card.pci-0000_00_03.0", description: "Built-in Audio", api: "alsa" };
const BT: DeviceRef = DeviceRef { name: "bluez_card.AA_BB_CC_DD_EE_FF", description: "WH-1000XM5", api: "bluez5" };

#[test]
fn a_card_output_is_the_device_and_its_route() {
    let r = RouteRef { name: "analog-output-lineout", description: "Line Out" };
    assert_eq!(output_uid(&CARD, Some(&r)), "alsa_card.pci-0000_00_03.0#analog-output-lineout");
}

#[test]
fn bluetooth_is_one_output_whatever_the_profile() {
    let a2dp = RouteRef { name: "a2dp-output", description: "A2DP" };
    let hfp = RouteRef { name: "headset-output", description: "Headset" };
    assert_eq!(output_uid(&BT, Some(&a2dp)), "bluez_card.AA_BB_CC_DD_EE_FF");
    assert_eq!(output_uid(&BT, Some(&hfp)), output_uid(&BT, Some(&a2dp)));
}

#[test]
fn a_device_without_an_output_route_is_the_device() {
    assert_eq!(output_uid(&CARD, None), "alsa_card.pci-0000_00_03.0");
}

#[test]
fn names_say_the_port_only_when_the_card_has_several() {
    let spk = RouteRef { name: "analog-output-speaker", description: "Speakers" };
    assert_eq!(output_name(&CARD, Some(&spk), 2), "Speakers");
    assert_eq!(output_name(&CARD, Some(&spk), 1), "Built-in Audio");
}
```

  In `desktop/tests/linux_audio.rs` (hardware-gated):
  - `outputs_list_real_sinks_by_uid_not_node_name`: Every output uid contains no `alsa_output.` prefix. The current output is in `outputs()`.
- [ ] **Step 2: Run them.** Run on the Mac: `cd desktop && cargo test --test output_identity`. Run on the VM: `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_audio`. Expected: FAIL (missing module).
- [ ] **Step 3: Implement** `output_identity` and `LinuxAudio::{outputs, current_output, poll_events}`. A sink's route is the device's output route whose `device` equals the sink's `profile_device`. Leave `route_builder` as `unimplemented!()` until Task 3; nothing calls it before then.
- [ ] **Step 4: Run the tests.** Expected: PASS on the Mac and the VM.
- [ ] **Step 5: Commit**: `feat(linux): outputs identified by device and port, one per Bluetooth headset`

### Task 3: The route: a long-lived sink, the output stream and the default

**Files:**
- Create: `desktop/src/platform/linux/sink.rs` (`SinkOwner`), `desktop/src/platform/linux/route.rs` (`LinuxRouteBuilder`, `LinuxRoute`), `desktop/src/platform/linux/journal.rs`
- Modify: `desktop/src/platform/linux/pw.rs` (new `Cmd` variants), `desktop/src/platform/linux/audio.rs` (`route_builder`, default-change handling)
- Test: `desktop/tests/linux_route.rs`, `desktop/tests/linux_journal.rs` (not hardware-gated: it uses a temp dir)

**Interfaces:**
- Consumes: `sink_policy::{fallback_output, on_default_changed, startup_restore, DefaultChange, Sink}` (stage 1), `Pw`, `Cmd`, `sink_for_uid`.
- Produces:
  - `journal::Journal::at(dir: PathBuf) -> Journal`, `Journal::standard() -> Journal` (the path from the Global Constraints), `fn read(&self) -> Option<String>`, `fn write(&self, sink: &str)`, `fn clear(&self)`.
  - `Cmd::EnsureSink` creates the input stream (the virtual sink) once. It remembers `configured_sink` in the journal, and then sets `default.configured.audio.sink` to `{"name":"audiocurve"}`.
  - `Cmd::Connect { route_id: Uuid, target: String, engine: Arc<Engine> }` (re)creates the output stream to `target`, running `engine`. `SharedEngine` is an `Rc` and stays on the UI thread; the builder sends the `Arc<Engine>` it holds at build time.
  - `Cmd::Disconnect` destroys only the output stream.
  - `Cmd::ReleaseSink` writes the journal's value back to `default.configured.audio.sink`, destroys both streams and clears the journal.
  - `LinuxRouteBuilder` implements `RouteBuilder`. `build(uid)` sends `EnsureSink` when needed, then `Connect` to `sink_for_uid(uid)`. `LinuxRoute::tear_down` sends `Disconnect`.
  - The sink is released when the `RouteController` has no route and none is pending, for example when processing is Off, the output is not in Active on, the app quits or the death latch trips. `LinuxAudio` watches the route state through `poll_events` and the builder's drop. The exact hook is the builder's call, but it must cover every path where `RouteController` ends with no route.
  - `fn restore_stale_default(pw: &Pw, journal: &Journal)` runs once in `LinuxAudio::new`, before anything else, using `startup_restore`.

The data path follows the spike:
- two streams with an `rtrb` ring between them, holding one quantum of prefill;
- the output side writes exactly one quantum per cycle;
- the `Engine` runs on the output side inside `catch_unwind`, as `MacRoute` does. A panic outputs silence and pushes `RenderFailed`;
- a process callback that stops for more than 2 s pushes `RouteStalled`, through the same check as `macos/route.rs`;
- a rate change on the sink's format pushes `SampleRateChanged`;
- the first non-zero input sample pushes `CaptureWorks`. `CaptureLooksDenied` is never sent.

Default changes are handled in `LinuxAudio` with `on_default_changed("audiocurve", new, current)`:
- `Reassert` and `SwitchTo(uid)` set the configured default back to `audiocurve`;
- `SwitchTo` also pushes `OutputsChanged`, and the model rebuilds for the new output;
- when the current device disappears, `fallback_output("audiocurve", journal, sinks)` picks the next one. `None` tears down and releases.

- [ ] **Step 1: Write the failing tests.**

  `desktop/tests/linux_journal.rs`:
  - `the_journal_round_trips_and_clears`: In a temp dir, `read()` returns `None`, then after `write("alsa_output.x")` it returns `Some("alsa_output.x")`, and after `clear()` it returns `None`.
  - `the_standard_journal_is_under_xdg_state_home`: With `XDG_STATE_HOME=/tmp/s`, the path is `/tmp/s/audiocurve/default-sink`.

  `desktop/tests/linux_route.rs` (hardware-gated). Each test restores the default with `wpctl set-default` in a drop guard:
  - `building_a_route_makes_audiocurve_the_default_and_tearing_down_keeps_it`: Build a route for the current output. Within 2 s the configured default is `audiocurve` and an `audiocurve-out` node targets the real sink. Tear down, and `audiocurve` is still the default with no `audiocurve-out` node.
  - `releasing_restores_the_users_default_and_clears_the_journal`: After `ReleaseSink`, the configured default is the original sink and the journal is empty.
  - `a_stale_default_from_a_killed_run_is_restored_at_start`: Run `pw-loopback` with `node.name=audiocurve` as a child, `wpctl set-default` it, write the original sink to the journal and `kill -9` the child. A new `LinuxAudio::new` then restores the configured default to the original within 1 s. **(Review Focus 1)**
  - `picking_another_output_in_the_desktop_switches_and_reasserts`: With a route running and a second sink present (a `pw-loopback` null sink as the "other device"), `wpctl set-default <other>` makes an `OutputsChanged` arrive. Within 2 s the configured default is `audiocurve` again.
- [ ] **Step 2: Run them.** Run on the Mac: `cargo test --test linux_journal`; it is `cfg(linux)`, so 0 tests run. Run on the VM: `cargo test --test linux_journal && AUDIOCURVE_HW_TESTS=1 cargo test --test linux_route -- --test-threads=1`. Expected: FAIL.
- [ ] **Step 3: Implement** `Journal`, `SinkOwner`, `LinuxRouteBuilder`/`LinuxRoute`, `restore_stale_default` and the default-change handling.
- [ ] **Step 4: Run them on the VM.** Then do a listening check with the user: play music in the VM, toggle AudioCurve on and off, and confirm the sound continues each time. Expected: PASS, and the user confirms.
- [ ] **Step 5: Commit**: `feat(linux): the system-wide route through a long-lived AudioCurve sink`

### Task 4: Volume, including the desktop's volume keys

**Files:**
- Create: `desktop/src/platform/linux/volume.rs` (`LinuxVolume`)
- Modify: `desktop/src/platform/linux/pw.rs` (`Cmd::SetRouteVolume { device_id: u32, route_index: i32, route_device: i32, volumes: Vec<f32>, mute: Option<bool> }`, and a listener on AudioCurve's own node `Props`)
- Test: `desktop/tests/linux_volume.rs`

**Interfaces:**
- Consumes: `Graph`/`RouteInfo` (Task 1), `sink_for_uid` and the output uid (Task 2).
- Produces: `LinuxVolume::new(pw: Arc<Pw>) -> LinuxVolume`, which implements `Volume`.
  - `snapshot(uid)` returns element 0 = the mean, and 1…n = the channels, as linear 0…1 values.
  - `set_max(uid)` sets every channel to 1.0.
  - `restore` writes the channels back. A channel the device no longer has is `NotWritable`, and a write PipeWire refuses is `Failed`.
  - `is_muted` and `is_settable` read the device's output route.
- **Mirroring.** While AudioCurve's sink exists:
  - a change to its `Props` (`channelVolumes`, `mute`) is applied to the current device's route, and the sink's own `channelVolumes` is set back to 1.0;
  - a change on the device's route is written to the sink's `Props`, so the desktop slider shows the device level;
  - a guard stops the two directions from ping-ponging: ignore the echo of a value the app just wrote.

- [ ] **Step 1: Write the failing hardware tests** in `desktop/tests/linux_volume.rs`. Each restores the volume in a drop guard:
  - `snapshot_set_max_and_restore_round_trip`: snapshot, `set_max`, check 1.0, `restore`, then check the original within 0.01.
  - `volume_keys_on_audiocurve_reach_the_device_and_the_input_stays_at_unity`: With a route running, `wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.3` makes the device's route read 0.3 within 1 s, while the AudioCurve node's `channelVolumes` reads 1.0. `wpctl set-mute @DEFAULT_AUDIO_SINK@ 1` makes the device read muted. **(Review Focus 4)**
- [ ] **Step 2: Run them on the VM.** Expected: FAIL.
- [ ] **Step 3: Implement** `LinuxVolume` and the mirroring.
- [ ] **Step 4: Run them on the VM.** Expected: PASS.
- [ ] **Step 5: Commit**: `feat(linux): device volume through its route, mirrored from the AudioCurve sink`

### Task 5: Test tone and activity

**Files:**
- Create: `desktop/src/platform/linux/tone.rs` (`LinuxTestTone`), `desktop/src/platform/linux/activity.rs` (`LinuxActivity`)
- Modify: `desktop/src/platform/linux/pw.rs` (`Cmd::StartTone { target: String }`, `Cmd::StopTone`; the tone's `ToneSynth` is shared with the stream through an `rtrb` command ring, not a lock)
- Test: `desktop/tests/linux_tone.rs`

**Interfaces:**
- Produces:
  - `LinuxTestTone::new(pw: Arc<Pw>)`, which implements `TestTone`. It plays `core::tone::ToneSynth` on a stream named `audiocurve-tone`, with `target.object = sink_for_uid(uid)` and `node.dont-reconnect = true`, so the tone never goes through AudioCurve's sink. `sample_rate(uid)` is the graph rate.
  - `LinuxActivity::new(pw: Arc<Pw>)`, which implements `Activity`. `others_playing()` is true when any `Stream/Output/Audio` node other than `audiocurve-*` is running.

- [ ] **Step 1: Write the failing hardware tests:**
  - `the_tone_plays_on_the_device_not_through_audiocurve`: With a route running, `start(current)` creates an `audiocurve-tone` node linked to the real sink and not to `audiocurve`. `is_playing()` is true, and after `stop()` the node is gone within 1 s.
  - `another_app_playing_is_seen`: `pw-play` of a 3 s file makes `others_playing()` true within 1 s. Our own tone does not.
- [ ] **Step 2: Run them on the VM.** Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them on the VM, and do a listening check with the user:** run the hearing test's first tone. Expected: PASS, and the user hears pulsed tones in the left ear first.
- [ ] **Step 5: Commit**: `feat(linux): hearing test tone straight to the device; other-app activity`

### Task 6: System and tray

**Files:**
- Create: `desktop/src/platform/autostart.rs`. It has no `cfg`: the paths and the `.desktop` contents are pure. Add `pub mod autostart;` to `platform/mod.rs`.
- Create: `desktop/src/platform/linux/system.rs` (`LinuxSystem`), `desktop/src/platform/linux/tray.rs` (`LinuxTray`), `desktop/src/platform/linux/icons.rs` (the three icon states as ARGB pixmaps, at 22 and 44 px)
- Modify: `desktop/Cargo.toml` (Linux deps: `ksni = { version = "0.3", features = ["blocking"] }`)
- Test: `desktop/tests/autostart.rs`, `desktop/tests/linux_tray.rs` (hardware-gated: needs a session bus with a StatusNotifier host)

**Interfaces:**
- Produces:
  - `autostart::autostart_path(env: impl Fn(&str) -> Option<String>) -> PathBuf`
  - `autostart::desktop_entry(exe: &Path) -> String`. Its contents include `[Desktop Entry]`, `Type=Application`, `Name=AudioCurve`, `Exec="<exe>" --login-item` (the path quoted), `X-GNOME-Autostart-enabled=true`, `NoDisplay=true`.
  - `LinuxSystem`, which implements `System`:
    - `launch_at_login()` is the autostart file's existence;
    - `set_launch_at_login(on)` writes or removes the file;
    - `set_dock_icon` and `open_capture_settings` do nothing;
    - `app_name(id)` returns the id.
  - `LinuxTray::new(waker: Waker) -> LinuxTray`, which implements `Tray` with `ksni`:
    - the menu comes from `&[MenuItem]` with the same mapping as `MacTray`, and clicks queue `MenuAction`s;
    - `activate` (left click, where the host sends it) queues `MenuAction::OpenWindow`;
    - `is_available()` reads an `AtomicBool`. It must never make a D-Bus call. A watcher thread updates the flag from `org.kde.StatusNotifierWatcher` `NameOwnerChanged` and from `IsStatusNotifierHostRegistered` together with the `StatusNotifierHostRegistered`/`Unregistered` signals, and calls the waker when the flag changes.
    - `set_visible(false)` removes the ksni service, and `true` spawns it again.

- [ ] **Step 1: Write the failing tests.**

  `desktop/tests/autostart.rs`:

```rust
use audiocurve_app::platform::autostart::*;
use std::path::{Path, PathBuf};

#[test]
fn autostart_lives_under_xdg_config_home_or_dot_config() {
    let env = |k: &str| (k == "XDG_CONFIG_HOME").then(|| "/x/cfg".to_string());
    assert_eq!(autostart_path(env), PathBuf::from("/x/cfg/autostart/audiocurve.desktop"));
    let home = |k: &str| (k == "HOME").then(|| "/home/u".to_string());
    assert_eq!(autostart_path(home), PathBuf::from("/home/u/.config/autostart/audiocurve.desktop"));
}

#[test]
fn the_entry_starts_hidden_with_the_quoted_binary() {
    let e = desktop_entry(Path::new("/opt/Audio Curve/audiocurve"));
    assert!(e.starts_with("[Desktop Entry]\n"));
    assert!(e.contains("\nExec=\"/opt/Audio Curve/audiocurve\" --login-item\n"));
    assert!(e.contains("\nType=Application\n") && e.contains("\nName=AudioCurve\n"));
}
```

  In `desktop/tests/linux_tray.rs` (hardware-gated):
  - `the_tray_is_available_on_a_desktop_with_a_host`: `is_available()` becomes true within 2 s.
  - `a_menu_click_comes_back_as_an_action`: Call the item's `Event` over D-Bus with `busctl --user call`, and the matching `MenuAction` is polled.
- [ ] **Step 2: Run them.** Run on the Mac: `cargo test --test autostart`. Run on the VM: `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_tray`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them, then do a visual check with the user:** check the icon's three states and the menu in Ubuntu. Expected: PASS, and the user confirms.
- [ ] **Step 5: Commit**: `feat(linux): launch at login via XDG autostart; StatusNotifier tray`

### Task 7: The Linux lifecycle: model owned by main, run_and_return, single instance, signals

**Files:**
- Modify: `desktop/src/lifecycle.rs`, adding the pure hidden-loop step (no `cfg`)
- Modify: `desktop/src/main.rs`
  - Add a `#[cfg(target_os = "linux")] mod linux`.
  - On Linux, `App` borrows the model from `main` instead of building it in `App::new`.
  - The fake-platform path becomes `cfg(not(any(target_os = "macos", target_os = "linux")))`.
- Create: `desktop/src/platform/linux/single_instance.rs`
- Modify: `desktop/Cargo.toml` (Linux deps: `zbus = { version = "5", default-features = false, features = ["blocking-api"] }`, `signal-hook` for Linux too)
- Create: `desktop/src/platform/linux/mod.rs::linux_platform(waker: Waker) -> Platform`, which assembles the platform with `wording: Wording::Linux`
- Test: `desktop/tests/lifecycle.rs` (pure), `desktop/tests/linux_lifecycle.rs` (hardware-gated)

**Interfaces:**
- Produces in `lifecycle`:
  - `#[derive(Debug, PartialEq, Eq)] pub enum HiddenStep { ShowWindow, Quit, Wait(Duration) }`
  - `pub fn hidden_step(quit: bool, show_requested: bool, until_deadline: Option<Duration>) -> HiddenStep`. `quit` comes first, then show. Otherwise it is `Wait(min(deadline, HIDDEN_TICK))`.
- Produces in `single_instance`:
  - `pub enum Instance { First(ShowRequests), Other }`
  - `pub fn claim(waker: Waker) -> Instance`. It requests `se.lindefors.audiocurve` with `DoNotQueue`. If the name is taken, it calls `Show` on the owner and returns `Other`, and the caller exits 0.
  - `ShowRequests::take(&self) -> bool` reports a pending `Show` call.
- The `main` loop on Linux:
  1. Claim the single instance.
  2. Create a `Parker` (a `Condvar`) whose waker also calls the egui repaint while a window runs.
  3. Build `linux_platform`, the `ProfileStore` and the `AppModel`.
  4. Install the signal thread (SIGTERM/SIGINT/SIGHUP set a quit flag and wake the parker; a second signal releases the sink directly and exits) and the panic hook (release the sink, then abort).
  5. Loop:
     - while the window is wanted, `run_native` with `run_and_return: true`, the `App` holding `&mut AppModel` through an `Rc<RefCell<_>>`;
     - when it returns with the model not shut down, run the hidden loop: `hidden_step` → tick the model, poll the tray actions and `ShowRequests`, then park on `Wait` or start a new window run on `ShowWindow`;
     - `Quit` → `m.quit()`, then the sink is released and the process returns.
- On Linux the close button follows `lifecycle::on_close_request`, as on macOS: background mode closes the window (the run returns), and foreground mode quits. A login-item start (`--login-item` in `std::env::args`) begins in the hidden loop.

- [ ] **Step 1: Write the failing tests.**

  `desktop/tests/lifecycle.rs`:

```rust
use audiocurve_app::lifecycle::{HIDDEN_TICK, HiddenStep, hidden_step};
use std::time::Duration;

#[test]
fn hidden_loop_quits_first_then_shows_then_waits_at_most_a_tick() {
    assert_eq!(hidden_step(true, true, None), HiddenStep::Quit);
    assert_eq!(hidden_step(false, true, None), HiddenStep::ShowWindow);
    assert_eq!(hidden_step(false, false, None), HiddenStep::Wait(HIDDEN_TICK));
    assert_eq!(
        hidden_step(false, false, Some(Duration::from_millis(40))),
        HiddenStep::Wait(Duration::from_millis(40))
    );
}
```

  `desktop/tests/linux_lifecycle.rs` (hardware-gated; it runs the built binary in the user's session with `AUDIOCURVE_TEST_ROUTE_THEN_WAIT=unmuted`, the Linux counterpart of the macOS test mode):
  - `sigterm_restores_the_default_before_exit`: Start the binary, wait until the configured default is `audiocurve`, send SIGTERM, and the process exits 0 with the configured default back on the original sink. **(Review Focus 2)**
  - `a_second_start_asks_the_first_to_show_and_exits`: Start the binary normally, then start it again. The second exits 0 within 2 s, the first receives `Show` (a test hook prints `show-requested` to stderr), and only one `audiocurve` node exists. **(Review Focus 5)**
- [ ] **Step 2: Run them.** Run on the Mac: `cargo test --test lifecycle`. Run on the VM: `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_lifecycle -- --test-threads=1`. Expected: FAIL.
- [ ] **Step 3: Implement** `hidden_step`, `single_instance`, `linux_platform`, the `main.rs` `linux` module and the test mode.
- [ ] **Step 4: Run all the tests.** Run on the Mac: `make test`. Run on the VM: `cargo test && AUDIOCURVE_HW_TESTS=1 cargo test -- --test-threads=1`. Then do a check with the user, one scenario at a time:
  1. Start the app, then close the window. The sound stays processed.
  2. Start it again from a terminal. The window comes back.
  3. Choose Quit in the tray menu. The default returns to "Built-in Audio".
  4. Log out and back in with launch at login on. The app starts hidden.
  5. Run it under X11 (`libxkbcommon-x11-0` installed) and repeat 1–2.

  Expected: PASS, and the user confirms each scenario.
- [ ] **Step 5: Commit**: `feat(linux): app lifecycle with run_and_return, single instance and signal-safe teardown`

### Task 8: Documentation

**Files:**
- Modify: `docs/manual-test.md` (a Linux section with the Task 3–7 user checks), `README.md` (a Linux paragraph under "Using it", plus the limitation that streams pinned to a specific device bypass AudioCurve; no download section until stage 3), `desktop/README.md` (building on Linux: `libpipewire-0.3-dev clang pkg-config libxkbcommon-dev libwayland-dev`)

- [ ] **Step 1: Write the sections.**
- [ ] **Step 2: Check the links and commands** by running the build commands from `desktop/README.md` on the VM in a fresh clone. Expected: the build succeeds.
- [ ] **Step 3: Commit**: `docs: Linux build, use and manual test`
