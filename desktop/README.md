# AudioCurve egui app

The AudioCurve app for macOS and Linux, in Rust and egui. `make release` in the repository root
builds it into `AudioCurve.app`, next to the Swift AUv3 extension (`AU/`).

- `src/model/`: the app's state and logic, without platform code.
- `src/ui/`: the window, drawn from the model.
- `src/platform/`: the traits the model talks to, and what is behind them: `macos/`, `linux/` and
  `fake.rs`, a made-up platform for tests and screenshots.

## Run

```sh
cd desktop
cargo run
```

**This is the real app, not a demo.** On macOS and Linux it:

- captures what the computer plays and plays it, processed, on your current output, if that output
  is ticked under **Active on**
- reads and writes your own profiles and settings: `~/Library/Application Support/audiocurve` on
  macOS, `$XDG_DATA_HOME/audiocurve` (or `~/.local/share/audiocurve`) on Linux
- on macOS, moves the settings of the old Swift app over at its first start.

Quit an installed AudioCurve first: on macOS the sound is processed twice otherwise, and on Linux
only one instance runs.

To work without real devices and without your own profiles, use the fake platform: run the tests
(below), or draw the window's screens as pictures with
`cargo run --example screenshots -- <out dir>`. Both keep their profiles in temporary folders.

`cargo run -- --version` prints the version and exits. It is `dev` unless the build sets
`AUDIOCURVE_VERSION`, as `make release` and `scripts/package-linux.sh` do.

The window follows the system's light or dark appearance and language.

## Linux

On Linux the app runs on the real platform in `src/platform/linux/`: PipeWire for the audio,
a StatusNotifier tray icon (`ksni`), XDG autostart for launch at login, and a D-Bus name
(`se.lindefors.audiocurve`) so that only one instance runs. It needs PipeWire with
WirePlumber, which current Ubuntu, Fedora and Debian use.

Build dependencies, on Ubuntu or Debian:

```sh
sudo apt install build-essential pkg-config clang libpipewire-0.3-dev libxkbcommon-dev libwayland-dev
```

On Fedora: `sudo dnf install gcc pkgconf clang pipewire-devel libxkbcommon-devel wayland-devel`.

Under X11 (or XWayland) the app also needs `libxkbcommon-x11` at runtime
(`libxkbcommon-x11-0` on Ubuntu).

```sh
cd desktop
cargo run --release
```

The tests that talk to the session's PipeWire, tray and D-Bus are skipped unless asked for. Run
them in a desktop session, with nothing else using AudioCurve, one at a time:

```sh
AUDIOCURVE_HW_TESTS=1 cargo test -- --test-threads=1
```

They change the default output and the device volume, and put both back when they end.

## Test

```sh
cd desktop
cargo test
cargo clippy --all-targets -- -D warnings
```

The UI tests draw with `egui_kittest` on wgpu, so they need a GPU (any Mac has one). The tests that
need real audio devices are skipped unless `AUDIOCURVE_HW_TESTS=1` is set.

## Screenshots

```sh
make screenshots
```

This draws the audiogram, gain, spectrum, hearing-test-running and hearing-test-result
screens, light and dark, as 1800 px wide PNGs (900 × 720 at 2×), in English, with a made-up
example audiogram and a temporary profile store, and copies them into `docs/screenshots/` under
the main README's names. To write them elsewhere: `cargo run --example screenshots -- <out dir>`.
