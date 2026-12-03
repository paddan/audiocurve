# Linux spike findings

Date: 2026-11-28
Spec: [2026-11-28-linux-app-design.md](2026-11-28-linux-app-design.md) · Plan: `docs/superpowers/plans/2026-11-28-linux-app-stage1.md`, Task 1

**Environment.** UTM/QEMU VM on Apple silicon running Ubuntu 26.04.1 LTS (aarch64) with GNOME on Wayland and the `ubuntu-appindicators` extension. PipeWire and WirePlumber 1.6.2. Rust 1.100. The sound card is QEMU's HDA, "Built-in Audio" with one Line Out route. Bluetooth headphones and a multi-port card were not available, and neither was KDE.

The spike code lived in `~/spikes/{route,win,tray}` on the VM and is not kept.

## 1. Hiding the window on Wayland

All runs used eframe 0.37 (`wgpu`, `wayland`, `x11`) on GNOME Wayland. The user watched the screen.

| Attempt | Hides? | Comes back? | App logic while hidden |
|---|---|---|---|
| `ViewportCommand::Visible(false)`, later `Visible(true)` + `Focus` | yes | **no**: not on screen, not in the overview, not in the dock, also 30 s later | keeps running |
| `ViewportCommand::Minimized(true)` | yes | — | **stops**: no `ui()` call after minimising, so the model would not tick |
| Root created invisible, UI in a child viewport that is closed and reopened | yes | **no** | keeps running |
| **`NativeOptions::run_and_return = true`: close the window, return from `run_native`, run without a window, call `run_native` again** | yes | **yes**: the second window appeared | the caller's own loop runs (4 ticks logged) |

**Recommendation for stage 2: `run_and_return`.**
- On Linux, closing the window ends `run_native`.
- `main` then runs its own loop with no window. It ticks the model every `HIDDEN_TICK` (250 ms), polls the tray and the single-instance channel, and calls `run_native` again when the window is asked for.
- The `AppModel` and the `Platform` must therefore live outside `eframe::App`, owned by `main`, and be lent to each run. Today `App::new` builds them in eframe's creation callback.
- macOS keeps `Visible(false)`.

**X11 not tested.** Under XWayland the binary panicked in `xkbcommon-dl` because `libxkbcommon-x11.so.0` is missing on a default Ubuntu install. That package (`libxkbcommon-x11-0`) becomes a dependency of the .deb/.rpm and must be bundled in the AppImage. X11 hiding is still to be checked in stage 2. winit implements `set_visible` on X11, so `run_and_return` is expected to work there too and can be the one Linux path.

The Mesa messages `ZINK: failed to choose pdev` and `libEGL ... dri2 screen` are VM noise (virtio-gpu), harmless here.

## 2. The loopback route

**Behaviour, with `pw-loopback`** (capture side `media.class=Audio/Sink node.name=audiocurve node.description=AudioCurve`, playback `target.object=<real sink> node.dont-reconnect=true`):
- `wpctl set-default <our id>` writes both `default.audio.sink` and `default.configured.audio.sink` = `audiocurve` in the `default` metadata. A playing `pw-play` stream moves to our sink.
- **`kill -9`.** Our nodes vanish. WirePlumber moves the playing stream to the real sink, and `default.audio.sink` falls back to the real sink. **But `default.configured.audio.sink` stays `audiocurve`.**
- **Starting again** with the same `node.name`: WirePlumber makes our sink the default again by itself, because the configured value still names it.
- This confirms the spec's journal and `startup_restore`. A stale configured value is real. It is harmless while the app runs, but it wrongly re-captures the default whenever any later run creates the sink, and the user's own choice is lost until it is restored.

**In Rust, with `pipewire` (pipewire-rs) 0.10.1 and `rtrb`.** The spike had two `pw_stream`s:
- an `Input` stream with `media.class=Audio/Sink`, which acts as the virtual sink;
- an `Output` stream with `target.object` and `node.dont-reconnect`, playing to the device;
- a lock-free ring between them, and `audiocurve_dsp::Handle::process` on the output side.

Results:
- Routing works: `pw-play → audiocurve → (kernel) → audiocurve-out → alsa_output…`.
- No allocation or locking on the data thread.
- The format is F32LE, stereo, 48 kHz, with position FL/FR.
- With `node.latency = 256/48000` on both streams, the VM's ALSA driver still runs at a 1024 quantum because QEMU's HDA uses period-size 1024. The ring held a steady 1280 frames: one quantum plus the 256-frame prefill. There were 0 underruns once running, and a few xruns (ERR 75) at start.
- **The two-stream shape adds one quantum of latency.** The two streams are not linked in the graph, so their order within a cycle is not guaranteed and the ring must hold a quantum. That is 5.3 ms at 256 frames and 21 ms at 1024, on top of the kernel's 8 ms.
- **`pw_filter` (one node with input and output ports) would avoid that, but pipewire-rs 0.10.1 does not wrap it.** It has no `filter` module, so it means `pipewire-sys` and `unsafe`.
- **Recommendation for stage 2:** start with two streams. The latency is acceptable at the usual 256–1024 quanta, and the code is safe. Keep the route behind `LinuxRouteBuilder`, so a `pw_filter` version can replace it if latency on real hardware is not acceptable.
- Pitfall: the output side must write exactly one quantum per cycle, not "whatever fits in the buffer". The spike's first version capped at 1024 while the input delivered 2048 frames and underran (75 520 samples). The output should use the cycle's requested size (`pw_buffer.requested`, which the 0.10.1 `Buffer` does not expose, so take it from `pipewire-sys` or track the input quantum).
- **Rebuilding only the output side** (`pw-cli destroy <audiocurve-out>`) while `pw-play` plays: the stream stays linked to `audiocurve`, and the default stays `audiocurve`. This confirms the spec's long-lived sink: rebuild the output stream, keep the sink.

## 3. Output identity

From `pw-dump` on the VM:
- **Device** (`media.class=Audio/Device`): `device.name = alsa_card.pci-0000_00_03.0`, `device.description = Built-in Audio`, `device.bus-path`, `device.form-factor`. Its `Route` params carry `index`, `name` (for example `analog-output-lineout`), `direction`, `device` (the profile device number) and `description` ("Line Out").
- **Sink node**: `node.name = alsa_output.pci-0000_00_03.0.analog-stereo`, `device.id = 48` (the device's object id, not stable), `card.profile.device = 3`, `device.profile.name = analog-stereo`, `priority.session = 1009`.
- **Stable identity available:** `device.name` plus the active output `Route.name` for the node's `card.profile.device`. On a multi-port card, speakers and headphones are different routes of one profile device, so the route name is what tells them apart.

**Recommendation:** uid = `"{device.name}#{route.name}"`, and `"{device.name}"` alone when the device reports no output route (virtual or odd devices). The display name is `Route.description` when there is more than one output route, otherwise `device.description`.

**Not verified (no hardware in the VM):**
- **Bluetooth.** By PipeWire's naming, `device.name = bluez_card.<address>` stays the same across A2DP and HSP/HFP, while the node and the route names change between profiles (for example `a2dp`/`headset` variants). So for Bluetooth the uid should be `device.name` alone, without the route. This must be checked on real hardware before stage 3 ships, since it decides saved profile assignments.
- **A multi-port card switching routes** (jack-detection between speakers and headphones). Same caveat.

## 4. Volume

- A real device's volume lives on its **`Route` param props**: `channelVolumes` (cubic, so `wpctl set-volume … 0.5` reads back as `0.125` = 0.5³) and `mute`. This confirms the spec.
- **While our sink is the default, the desktop slider and media keys act on our sink, not the device.** Setting the default sink to 0.3 changed our node to 0.30 and left the device at 0.50. Our stream's volume would also attenuate the signal before the kernel.
- So stage 2 must listen for `Props` changes on our node, apply them to the device's `Route` volume, and reset our node to unity. It must also mirror device changes back to our node, so the slider shows the device level. This confirms the spec's design, and it is needed, not optional.

## 5. Tray

- `ksni` 0.3.8 (blocking API, no GTK) on Ubuntu GNOME with the AppIndicator extension. The icon showed, and the menu worked: check items, a disabled status line, a submenu, separators and Quit. Switching between three ARGB pixmap states (filled, ring, crossed) updated the icon live. The user confirmed all of this.
- **Left click opened the menu, not `activate`.** No `activate` event was logged. AppIndicator hosts show the menu on any click. "Left click opens the window" therefore works only on hosts that send `Activate`, such as KDE. Elsewhere "Open AudioCurve…" in the menu is the way.
- **Detection:** `org.kde.StatusNotifierWatcher` is owned by `gnome-shell`, and its `IsStatusNotifierHostRegistered` property reads `true`. A host restart (plasmashell, or the extension being toggled) was not tried. Stage 2 should watch `NameOwnerChanged` for the watcher and the `StatusNotifierHostRegistered`/`Unregistered` signals.

## Not covered, to do in stage 2

- KDE Plasma: the tray `Activate`, Wayland hiding and `run_and_return`.
- X11 (after installing `libxkbcommon-x11-0`).
- Bluetooth and multi-port identity.
- Latency on real hardware.
- A tray host restart.
