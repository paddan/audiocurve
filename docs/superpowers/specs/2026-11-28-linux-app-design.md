# Linux app: AudioCurve on PipeWire

Date: 2026-11-28
Status: approved by the user (2026-11-28)

## Intent

AudioCurve should be usable by anyone who runs Linux. The Rust/egui app in `desktop/` was built port-ready on purpose ([2026-11-18-egui-app-design.md](2026-11-18-egui-app-design.md)): the model, UI, `audiocurve-core` and `audiocurve-dsp` contain no macOS code, and everything platform-specific sits behind the traits in `desktop/src/platform/mod.rs` (`Audio`, `Volume`, `TestTone`, `Activity`, `System`, `Tray`). This work writes the Linux implementation of those traits, the Linux side of the app lifecycle in `main.rs`, and the packaging.

## What the app does

AudioCurve is hearing compensation for everything the computer plays. It takes all system audio, shapes it to the user's own audiogram and plays it on the current output device, for any app and any output. It is a personal hobby project, not a medical device. The Linux app does the same as the macOS app, described here without platform details:

- **System-wide processing.** All sound the computer plays is captured, run through the DSP kernel (`audiocurve-dsp`) in the app's own process and played on the real output device. The kernel never allocates or locks on the audio thread and adds about 8 ms of latency.
- **The prescription.** Each ear has a 12-band filterbank with wide dynamic range compression (WDRC) per band: soft sounds get more gain than loud ones. There are two fittings per ear, **Speech** (NAL-inspired) and **Music** (near-linear, warmer), and an **Auto** mode in which a classifier glides between them. **Strength** scales the whole prescription, each band has a trim, and **Tone** (Clear ↔ Warm) tilts the balance.
- **Hearing safety.** A maximum output level (**Ceiling**) is enforced by a cross-band output budget and a true-peak limiter, with a hard clamp as the final guarantee. A **Safety** meter shows how hard it works, and turning the limiter off asks for confirmation.
- **Levels.** **Input level** drives the compressors, **Output level** sets how close the output sits to the ceiling, and **Auto level** picks an output level that keeps the limiter idle.
- **The window.** **Bypass (A/B)** for comparing with and without AudioCurve, a status line, three views (**Audiogram** editor, **Gain** per band, live **Spectrum** per ear), the profile menu (save, save as, rename, duplicate, delete), the controls and the In/Out/Safety meters.
- **The audiogram editor.** Thresholds in dB HL from 125 Hz to 8 kHz per ear, by dragging, typing or the keyboard. Profiles are named and saved, and the latest one is restored.
- **The hearing test.** About 10–15 minutes, both ears, 11 frequencies, with pulsed tones and a clinical-style staircase, reliability checks (a retest at 1 kHz, silent catch trials) and an asymmetry warning. It asks whether the headphones are **In-ear** or **Over-ear**, sets the output volume to maximum and controls the level digitally with a hard cap per frequency, and restores the volume afterwards, also after a crash or a disconnect. It refuses to start while the output is muted, other sound is playing or AudioCurve runs elsewhere. The result is saved as a profile assigned to that output.
- **Profile per output.** Each output has its own profile and level settings. Under **Active on** the user ticks the outputs to process: on the others the sound plays as if AudioCurve were not running. When the output changes, the app loads that output's profile and settings.
- **The menu** (menu bar on macOS, system tray icon on Linux). **AudioCurve on**, a status line, **Profile**, **Active on** with a **Profile for <output>** submenu per output, **Open AudioCurve…**, **Settings…** and **Quit**. The icon is filled while processing, an outline while paused or starting, and crossed out when off or failed.
- **Settings.**
  - **Process all sound in the background** (on by default): processing goes on with the window closed. Turned off, the app is an ordinary app that starts in Bypass and quits when its window closes.
  - **Show in menu bar.**
  - **Launch at login**, which starts the app without its window.
- **Languages.** English, Swedish, Danish, Norwegian Bokmål, Finnish, German, French and Spanish, picked from the system locale.

On Linux there is no Audio Unit plugin, so "AudioCurve runs elsewhere" covers only other instances of the app.

## Goals

- A Linux build of the same app with the same features as on macOS: the main window (Bypass, Audiogram / Gain / Spectrum, the editor, profiles, controls, meters), the menu (on/off, status, profile, Active on with a profile per output, Open, Settings, Quit), Settings, the whole hearing test including volume to max and restore, profile per output, system-wide processing, the eight languages.
- Works on current PipeWire desktops: KDE Plasma, Ubuntu's GNOME (which ships the AppIndicator extension), Cinnamon, XFCE; on Wayland and X11.
- Delivered in two steps, in this order (decided by the user):
  1. **AppImage plus .deb and .rpm**, built by the release workflow and attached to the same GitHub release as the macOS zip.
  2. **Flatpak on Flathub**, once step 1 works.
- macOS behaves exactly as before.

## Non-goals

- **Vanilla GNOME** (for example Fedora Workstation without the AppIndicator extension) is not a target (decided by the user): not tested, not promised. The window fallback below happens to make the app usable there, nothing more.
- **PulseAudio-only systems, JACK, ALSA directly**: PipeWire only (PipeWire is the default on Fedora, Ubuntu 22.10+, Debian 12, Mint 22, Arch, openSUSE).
- Windows, the nih-plug plugin, Snap, packages in distribution repositories, new features.
- The Swift settings migration (`platform/macos/migrate.rs`, `migrate_swift.rs`) and `make screenshots`: macOS only, unchanged.

## Anti-goals

- **The user left without sound.** No way out of the app (quit, crash, kill, logout, hang detected by the watchdogs) may leave the default output pointing at a sink that is silent or gone, with nothing that brings the sound back.
- **Volume left at max after the hearing test**, also after a crash or a disconnected headphone (the same guarantee as on macOS).
- Linux code in `desktop/src/model/` or `desktop/src/ui/`, or any change in how the macOS app behaves.
- Requiring root, a system-wide PipeWire config change, or files outside the user's home directory to run.

## Approaches

Three questions were settled with the user.

**Distribution** (step order above):

- AppImage + .deb/.rpm: no sandbox, so the app can freely create a sink, change the default output and write an autostart file; quickest to get working; users update by hand.
- Flatpak on Flathub: widest reach and automatic updates, but the sandbox needs the PipeWire socket, autostart through the Background portal and the tray through StatusNotifier, and Flathub reviews broad permissions.
- **Both, in that order: chosen.** The design keeps the Flatpak differences behind the existing traits (autostart in `System`, tray in `Tray`), so step 2 adds implementations rather than reworking step 1.

**The menu bar icon:**

- Require a tray: simplest, but on desktops without one the app is unreachable after it starts.
- **A tray icon, with the window as fallback: chosen.** Where a StatusNotifier host exists, the app behaves as on macOS. Where none exists, the app opens its window on a normal start, and starting it again from the application menu brings the window back; processing goes on in the background when the window is closed.
- Window only on Linux: uniform, but loses the at-a-glance status.

**The system-wide route:**

- **A. Loopback inside the app: chosen.** The app registers a virtual sink named "AudioCurve" through PipeWire, makes it the default output, runs what arrives through the `Engine` and plays the result to the real output device, like `pw-loopback`. Same shape as macOS: DSP, meters, profile per output and hearing test all in one process. If the process dies its PipeWire nodes vanish and WirePlumber moves the streams to the next sink by itself. If the process hangs without dying, the sound hangs too; the route watchdogs (`RouteStalled`, `RenderFailed`) cover this as on macOS.
- B. A filter chain inside the PipeWire daemon, with `dsp` packaged as an LV2/LADSPA plugin the app only configures: survives the app dying or hanging, but needs a new plugin format (nih-plug has no LV2), config files under `~/.config/pipewire`, a meter and parameter channel between app and plugin, and is harder in Flatpak. Rejected.
- cpal: cannot create a virtual sink, so it cannot carry the route. Rejected for the route; the builder may still use it for the test tone, but a plain PipeWire stream is simpler since `pipewire-rs` is there anyway.

Prior art: EasyEffects uses the same virtual-sink approach on PipeWire and ships on Flathub, which shows both the route and the Flatpak permissions are workable.

## Design

### Where the code goes

- `desktop/src/platform/linux/` behind `#[cfg(target_os = "linux")]`, mirroring `platform/macos/`: `audio.rs`, `route.rs`, `volume.rs`, `tone.rs`, `system.rs`, `tray.rs`, plus a small module that owns the PipeWire thread.
- `main.rs` gets a `linux` module next to `mac` for the lifecycle (below). The existing `cfg(not(target_os = "macos"))` fake-platform path becomes `cfg(not(any(target_os = "macos", target_os = "linux")))`, so other systems still get the demo.
- Linux-only dependencies under `[target.'cfg(target_os = "linux")'.dependencies]`: `pipewire` (pipewire-rs, links `libpipewire-0.3`, present on every target distro), `ksni` (StatusNotifier over D-Bus, no GTK), and a D-Bus crate for single instance and, later, the portals. `signal-hook` moves from the macOS section to the common one.
- eframe on Linux needs the `wayland` and `x11` features (the current `default-features = false` turns them off).
- `ProfileStore::default_root` already resolves to `$XDG_DATA_HOME/audiocurve`. The diagnostic log (`route.log` on macOS) goes to `$XDG_STATE_HOME/audiocurve` (or `~/.local/state/audiocurve`).

### Audio: outputs and events (`LinuxAudio`)

- PipeWire runs on its own thread with its own main loop; `LinuxAudio` talks to it through channels and wakes the UI through the existing waker, like `MacAudio`'s `EventQueue`.
- `outputs()`: the `Audio/Sink` nodes, excluding AudioCurve's own sink.
- **Output identity (our call).** An `OutputDevice`'s uid comes from the device, not the node: `device.name` (for Bluetooth it carries the address) plus the port/route for cards with several outputs (for example speakers and headphone jack). A Bluetooth headset that switches between A2DP and HSP/HFP changes node, but it stays one output with one profile and one set of level settings, and the switch is not an output change. Display name: the device's description. Node ids and `node.name` are never stored. The uid ends up in saved profile assignments, so this must be settled before step 1 ships.
- `current_output()`: the real device the user has chosen. While AudioCurve's sink is the default, that is the device the route plays to, not the AudioCurve sink.
- **The chosen device disappears (our call).** While AudioCurve's sink is the default, WirePlumber will not pick a fallback for us, so the app does: the default remembered from before AudioCurve took over if that device is still there, otherwise the remaining real sink with the highest `priority.session` (WirePlumber's own rule). That becomes `current_output()`, sends `OutputsChanged`, and the model follows it as on macOS (profile per output, the hearing test stops). With no real sink left, the route is torn down and the remembered default restored.
- Events: `OutputsChanged` when sinks appear or go or the default changes; `SampleRateChanged` when the rate the route runs at changes; `RenderFailed` on a stream error or a panic in the process callback; `RouteStalled` when the process callback stops being called mid-run. `CaptureLooksDenied` is never sent on Linux (there is no capture permission); `CaptureWorks` is sent as on macOS once the input carries sound.

### The route (`LinuxRouteBuilder`)

- Builds, for one output device: an input side registered as a virtual sink (`media.class = Audio/Sink`, `node.name = audiocurve`, description "AudioCurve", stereo, f32) and an output side that plays to the chosen device by `target.object` and must never follow the default (or it would feed itself). The `Engine` runs between them on the PipeWire data thread, with the same panic catching as `MacRoute` (a panic outputs silence and reports `RenderFailed`).
- **The sink lives as long as processing runs (our call).** The core `RouteController` rebuilds the route on every output switch, rate change and retry. If the sink went with each rebuild, WirePlumber would move every stream to a real device for a moment, which can mean a burst of uncorrected sound from the speakers. So a long-lived owner in `platform/linux` keeps the sink, and the default pointing at it, while a route is wanted. Each `RouteBuilder::build` only (re)connects the output side to the device and swaps the engine; `tear_down` disconnects that side. The sink and the default are removed or restored only when processing stops (Off, quit, the current output not in "Active on", the death latch). Between a teardown and the next build the sink outputs silence for its streams.
- Whether that is two streams with a lock-free buffer between them (as `pw-loopback` does) or one `pw_filter` node with input and output ports is the builder's call after the spike. Requirements: no allocation or locking on the data thread, at least 256 frames per buffer as on macOS, latency no worse than the macOS route.
- **Default output.** When the route starts, the app remembers the current `default.configured.audio.sink` in the PipeWire `default` metadata, writes AudioCurve's sink there (what `wpctl set-default` does), and writes the remembered value back on every way out: teardown, quit, SIGTERM/SIGINT (logout), the panic hook. The remembered value is also written to a small file under `$XDG_STATE_HOME/audiocurve`, and on start, if the configured default is still AudioCurve's sink from a run that did not exit cleanly, the app restores it from that file before anything else. This mirrors the volume-restore journal.
- **The user picks another output while the route runs** (in the desktop's sound settings, which list "AudioCurve" as one of the outputs): the default moves away from AudioCurve's sink to a real device. The app treats that as the output having changed: the route is rebuilt for the new device, its profile and level settings load (profile per output, as on macOS), and AudioCurve's sink becomes the default again. If the user picks "AudioCurve" itself, nothing changes.
- **Known limitation:** streams pinned to a specific device (an app that chose its own output) do not go through AudioCurve, unlike the macOS tap, which catches every process. This goes in the README.

### Volume, test tone, activity

- **The desktop's volume slider and media keys (our call: as on macOS).** While AudioCurve's sink is the default, they act on that sink. Its volume and mute pass through to the real device's volume, and changes on the device are reflected back to the sink. The sink itself stays at unity gain into the `Engine`. The `Engine` sees the signal before the volume, as with the macOS tap, and the hearing test's volume to max and restore act on the device as before.
- `Volume` works on the real device through its `Route` parameter (channel volumes and mute), as `wpctl` does for ALSA and Bluetooth devices. `ElementRestore` keys are channel indexes. The restore journal and the "restore after a crash or disconnect" behaviour are the model's and stay as they are.
- `TestTone` plays the core's `ToneSynth` on a stream that targets the device directly and does not follow the default, so the tone never passes through AudioCurve's sink.
- `Activity::others_playing`: some output stream other than AudioCurve's own is in the running state.

### System (`LinuxSystem`)

- Launch at login: `~/.config/autostart/audiocurve.desktop` (`$XDG_CONFIG_HOME`), whose `Exec` passes a flag that sets `Launch::from_login_item`, so the app starts hidden as on macOS. In Flatpak (step 2) the same trait method goes through the Background portal instead; the implementation is picked at runtime from `FLATPAK_ID`.
- `set_dock_icon` and `open_capture_settings` do nothing on Linux.
- `app_name(id)`: the `application.name` of the PipeWire client, or the id itself.

### Tray and the window fallback

- `LinuxTray` uses `ksni`: the same `MenuItem` list as on macOS, the three icon states (`Active`, `Inactive`, `Problem`) as bundled pixmaps, and a left click on the icon opens the window (the Linux convention).
- **Tray availability.** `Tray` gains `fn is_available(&self) -> bool` (macOS and fake: always true). On Linux it is true while a `org.kde.StatusNotifierWatcher` with a registered host is on the session bus, and it is re-checked when the watcher appears or goes.
- **"Show in menu bar" (our call).** With a tray host, turning it off gives the no-tray lifecycle below, as if there were no host. Without a host, the setting is shown disabled with a one-line note that this desktop has no menu bar icons. The model reads `is_available` and passes it to the UI, so `ui/` stays free of Linux code.
- **Lifecycle without a tray:** a normal start shows the window; closing it hides it as in background mode and processing goes on; a login-item start stays hidden (the user chose launch at login, and the route runs). Quit is in the window (the menu items already shown there, plus Ctrl+Q).
- **Single instance and reopen.** Linux has no Dock click or `NSApplication.isActive`, so the app claims a D-Bus name on start. A second start finds the name taken, asks the running instance to show its window and exits. That is the Linux `check_reopen`. Keyboard shortcuts already map Cmd to Ctrl through egui's `Modifiers::COMMAND`.
- **Hiding the window on Wayland** is the main technical risk: winit cannot hide a window on Wayland (`set_visible` does nothing there), and `hide_window` relies on `ViewportCommand::Visible(false)`. The spike decides between: closing and re-creating the window (if eframe allows the event loop to run without a window), minimising instead of hiding, or running under XWayland. The behaviour the user sees must be "closing the window leaves no window and processing goes on".

### Platform wording

Some strings in `desktop/strings/Localizable.xcstrings` name the Mac or macOS: "what your Mac plays", "Stop other sound on the Mac.", "Open System Settings", "Show in menu bar". **Platform variants (decided by the user):**
- macOS keeps its strings word for word.
- Linux gets its own variant of each such string. For example "what your computer plays", "Stop other sound on the computer.", and "Show in the system tray" (or a wording that fits the tray). Strings for macOS-only actions that never appear on Linux, such as opening the capture settings, need no variant.
- The platform tells the model which variant to use (a platform flag or noun on `Platform`, the builder's call), so `ui/` contains no platform checks.
- The builder writes all eight languages for the Linux variants, and the user reviews the Swedish.
- The builder goes through the whole catalog for Mac wording, not only the examples above.

### Look

- The SF font is not there on Linux (`theme::apply` falls back to egui's default). **Our call:** bundle Inter (SIL OFL) for Linux, so the tuned theme looks as intended rather than in egui's default font. The rest of the theme stays.

### Testing

- Pure logic (tray fallback lifecycle, default-sink restore decisions, output-change handling) goes in testable functions, like `lifecycle.rs`, with tests that run everywhere.
- Hardware tests in `desktop/tests/linux_*.rs`, `#![cfg(target_os = "linux")]`, gated by `AUDIOCURVE_HW_TESTS=1` as on macOS: they need a running PipeWire and restore the default output and every volume before they return.
- CI: a Linux job in GitHub Actions runs `cargo test` for `dsp`, `core` and `desktop` (fake platform and logic tests). Whether CI also runs PipeWire headless for the route tests is the builder's call.
- Manual test on at least Fedora KDE, Ubuntu (GNOME with AppIndicator) and Linux Mint Cinnamon, Wayland and X11, with a wired output and Bluetooth headphones (which change node when the profile switches). `docs/manual-test.md` gets a Linux section.

### Packaging

**Step 1:**
- x86_64 first (our call; aarch64 can follow when someone asks).
- Built on the oldest supported base so the glibc works on all target distros: Debian 12 (glibc 2.36, PipeWire 0.3.65). Ubuntu 22.04 was the first choice, but its PipeWire 0.3.48 is too old for the `pipewire` crate (found 2026-12-02), and it plays through PulseAudio by default anyway.
- AppImage, .deb (`cargo-deb`) and .rpm (`cargo-generate-rpm`); the .deb and .rpm depend on `libpipewire-0.3`.
- A `.desktop` file, hicolor icons and an AppStream metainfo file (needed for Flathub later anyway).
- `release.yml` gets a Linux job that attaches these to the same release as the macOS zip.

**Step 2:**
- A Flatpak manifest with `--filesystem=xdg-run/pipewire-0`, `--socket=wayland` and `--socket=fallback-x11`, `--talk-name=org.kde.StatusNotifierWatcher`, ownership of the single-instance D-Bus name, and the Background portal for autostart.
- Then the Flathub submission.

## Order of work

1. **Spike (throwaway):** hiding the window on Wayland; a minimal loopback sink with `pipewire-rs` (latency, how to set the default, behaviour when killed); a `ksni` menu. Answers the open builder choices above.
2. `platform/linux`, the `main.rs` lifecycle, `Tray::is_available`, Linux CI.
3. Packaging step 1 and the release workflow.
4. ~~Flatpak and Flathub.~~ Dropped by the user on 2026-12-03: AppImage, .deb and .rpm are the Linux packages.

## Left to the builder

- Two streams or one `pw_filter` for the route; buffer sizes within the requirements.
- Which D-Bus crate; the exact single-instance name (derived from `se.lindefors.audiocurve`).
- The Wayland hiding mechanism, within the behaviour stated above.
- Whether CI runs a headless PipeWire.
- AppImage tooling.
