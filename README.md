<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/icon-dark.png">
    <img src="docs/screenshots/icon-light.png" width="128" height="128" alt="AudioCurve icon">
  </picture>
</p>

# AudioCurve

Hearing compensation for everything your Mac plays. AudioCurve shapes sound to your own audiogram, much like the headphone accommodations on iPhone with AirPods, but for any app and any output device. It runs in the background from the menu bar, or as an ordinary app, and needs no other software; the same processing is also available as an Audio Unit (AUv3) effect for other audio apps.

**[⬇ Download the latest release](https://github.com/paddan/audiocurve/releases/latest)** · macOS 27 on Apple silicon · Linux x86_64 with PipeWire

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/audiogram-dark.png">
  <img src="docs/screenshots/audiogram-light.png" alt="Audiogram editor">
</picture>

> **Not a medical device.** AudioCurve is a personal hobby project. It is not a hearing aid, it is not clinically validated, and it does not replace advice from an audiologist. The built-in hearing test is not a clinical audiogram. Keep the volume at a comfortable level.

## Download

### macOS

Requires macOS 27 on Apple silicon. Older versions are on the [Releases page](https://github.com/paddan/audiocurve/releases).

1. Download `AudioCurve-<version>-macos-arm64.zip` and unzip it.
2. Move `AudioCurve.app` to `/Applications`.
3. If the release notes say the build is ad hoc signed (not notarized), clear the download quarantine once:
   ```bash
   xattr -dr com.apple.quarantine /Applications/AudioCurve.app
   ```
4. Open `AudioCurve.app`. Its window opens, and it appears as an ear in the menu bar. The first time it processes sound, macOS asks for permission to record system audio: allow it, or AudioCurve cannot hear what your Mac plays.

### Linux

Requires an x86_64 Linux with PipeWire as the sound server (Debian 12, Ubuntu 24.04, Fedora 40 or newer, and most current distributions) and a system tray: KDE Plasma, or GNOME with the AppIndicator extension (Ubuntu has it). Each release has three files; pick one:

- **Debian, Ubuntu, Mint:** `audiocurve_<version>_amd64.deb`
  ```bash
  sudo apt install ./audiocurve_*_amd64.deb
  ```
- **Fedora, openSUSE:** `audiocurve-<version>-1.x86_64.rpm`
  ```bash
  sudo dnf install ./audiocurve-*.x86_64.rpm
  ```
- **Any distribution:** `AudioCurve-<version>-x86_64.AppImage`
  ```bash
  chmod +x AudioCurve-*-x86_64.AppImage
  ./AudioCurve-*-x86_64.AppImage
  ```
  The AppImage needs FUSE 3 (`fusermount3`, installed by default on current distributions; no `libfuse2`). Without FUSE, start it with `--appimage-extract-and-run`. **Launch at login** points at the AppImage file, so leave it where it is.

Start AudioCurve from the application menu. Your profiles are kept in your home directory, so uninstalling or upgrading keeps them.

Releases are built by the [Release workflow](.github/workflows/release.yml) whenever a `v*` tag is pushed.

## Features

- **Hearing test.** **Hearing test…** in the window measures your hearing in about 10–15 minutes, both ears, at 11 frequencies from 125 Hz to 8 kHz. It plays pulsed tones and finds each threshold with a clinical-style staircase. It checks its own reliability (a retest at 1 kHz and silent catch trials) and warns about asymmetric results. To keep the level under control it sets the headphone volume to maximum and sets the level digitally, with a hard level cap per frequency; the volume is restored afterwards, also after a crash or a disconnect. The result is relative to the headphones it was measured with (it is not a calibrated audiogram), so it asks whether they are **In-ear** or **Over-ear**. It is saved as a profile and assigned to that output. The test refuses to start while the output is muted, another app is playing sound, or another copy of the app is running. It does not see the Audio Unit in other hosts: if one of them processes the sound to your headphones, turn the effect off there first, or it changes the tones.
- **Profile per output.** Each output under **Active on** in the menu bar menu has its own profile (**Profile for <output>**), and the profile menu has **Use on <output>**. When the output changes, AudioCurve loads that output's profile and its level settings (Strength, Input and Output level, Tone, Soften S, Ceiling). Only the app follows the output. The Audio Unit in other hosts keeps its own profile, and what you save or choose there, **Use on <output>** included, does not change the app.
- **Audiogram editor.** Enter your hearing thresholds (dB HL, 125 Hz – 8 kHz) for each ear by dragging or typing. You can save several named versions, and the latest one is restored automatically.
- **Per-ear prescription.** A 12-band filterbank with wide dynamic range compression (WDRC) per band. Soft sounds get more gain than loud ones, and **Strength** scales the whole prescription. You can fine-tune each band with a per-band trim, and for speech with a per-band compression.
- **Two prescriptions.** Each ear gets a **speech** fitting (NAL-inspired, not NAL-NL2: more gain for soft sounds and a gentle high-frequency emphasis) and a **music** fitting (near-linear and warmer, with no bass cut). The compressors use two time constants, so the treble gain no longer follows every syllable.
- **Speech, Music or Auto.** Speech and Music use their own prescription and compressor time constants. In **Auto**, a lightweight classifier detects speech or music and glides between the two prescriptions and settings. The gain view shows both prescriptions. Music preserves quiet tails without downward expansion. In Speech, dynamic bands below −75 dBFS reduce their gain by up to a third of the soft boost (at most 18 dB). After a pause, a fast opening stage uses each band's peak to preserve short attacks.
- **Tone.** A **Clear ↔ Warm** control. Toward Warm it adds gain in the bass and low mids and lowers the loud-sound gain in the treble, for a fuller, softer sound that leaves soft treble sounds audible.
- **Soften S.** Softens S sounds in speech, for voices that sound lisping or sharp. From 4 kHz up, medium sounds get less gain, down to your prescribed gain for loud sounds at the most; soft sounds and music are not changed. It follows each ear's own prescription, so it does nothing where you need no gain, and at 0 % nothing changes. In the Gain view you can adjust each band on top of it.
- **Hearing safety.** A maximum output level (**Ceiling**, MPO) is enforced by a cross-band output budget with soft knees and a gentle true-peak limiter: a 5 ms smooth attack, with peaks detected on a 4× oversampled signal so inter-sample peaks stay under the ceiling. A hard clamp stays as the final guarantee. The band budget is independent per ear. Speech also limits each ear independently. In Music, the final limiter moves the less attenuated channel 25% of the way toward the lower linear gain to reduce stereo image shifts. Auto blends the two behaviours. The ceiling holds while processing is on and through the 50 ms fade in either direction; once AudioCurve is fully off for an output (Bypass, an output not under **Active on**, or the host's bypass of the Audio Unit), the sound passes through unchanged, only clamped at 0 dBFS. A **Safety** meter shows how hard the protection is working, and turning the limiter off asks for confirmation first.
- **Levels.** **Input level** sets how hard the compressors are driven, and **Output level** sets how close the output sits to the ceiling. **Auto level** picks an output level that keeps the limiter idle.
- **Live spectrum.** Input and output spectra per ear, with the ceiling marked.
- **Lab switches.** Turning off Compression gives each band its fixed loud-sound gain, even during quiet passages. Auto can still change the mix of the two prescriptions. The limiter and band budget stay active unless you turn off Limiter separately.
- **Bypass.** The crossfade tracks the relative level and phase of the processed and original audio to reduce cancellation without adding latency.
- **Realtime-safe DSP.** The Rust kernel never allocates or locks on the audio thread. It adds about 8 ms of latency (400 frames at 48 kHz), which it reports to the host.
- **Measurement tool.** `cargo run --release --example measure` in `dsp/` runs the kernel offline on made-up example audiograms. It writes distortion, gain-modulation, safety-stage, true-peak and tone-balance numbers to `dsp/measurements/report.md` (with a comparison against the 2.0.0 baseline), and with `-- --wav` also A/B WAV files. `cargo test --release --test measurements` fails if a metric gets worse.

| Gain per band | Spectrum |
|---|---|
| <picture>  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/gain-dark.png">  <img src="docs/screenshots/gain-light.png" alt="Gain view: bars per band with speech and music prescription ticks"></picture> | <picture>  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/spectrum-dark.png">  <img src="docs/screenshots/spectrum-light.png" alt="Spectrum view: input and output spectra with the ceiling"></picture> |

| Hearing test | Hearing test result |
|---|---|
| <picture>  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/hearingtest-running-dark.png">  <img src="docs/screenshots/hearingtest-running-light.png" alt="Hearing test running: the frequency, progress, the left and right ear with the tested ear lit, and the I hear it button"></picture> | <picture>  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/hearingtest-result-dark.png">  <img src="docs/screenshots/hearingtest-result-light.png" alt="Hearing test result: the measured audiogram for both ears, the profile name and Use on AirPods Pro"></picture> |

*The screenshots use a made-up example audiogram and made-up device names. They are drawn by the code itself, not captured from the screen: `make screenshots` draws the app's window on a fake platform, running the real kernel on generated noise.*

## Using it

`AudioCurve.app` captures what your Mac plays (a Core Audio process tap), runs it through AudioCurve and plays it on the current output device. Opening it from its app icon (Finder, the Dock, Launchpad, Spotlight) opens the window, also when it is already running.

The menu bar menu is a native macOS menu, so it looks like any other menu on your Mac.

**On Linux** (PipeWire), AudioCurve adds an output called "AudioCurve" and makes it the default, so everything that plays to the default output goes through it to your real device. Turning AudioCurve off, quitting it, or logging out puts your own default output back. The volume slider and the media keys still set your device's volume. The ear sits in the system tray: KDE has one built in, and on GNOME it needs the AppIndicator extension (Ubuntu ships it). Without a tray, close the window only with **Process all sound in the background** off, or open AudioCurve again from the application menu to get its window back; if AudioCurve is off, turn it on there with **AudioCurve on**. Apps that are set to play to a specific device, rather than the default, bypass AudioCurve. Virtual outputs from other apps (EasyEffects, loopbacks) are not offered as outputs, since they could play back into AudioCurve; picking one as the default makes AudioCurve step aside. The packages are described under [Download](#linux).

- **Menu bar menu:** click the ear. It has **AudioCurve on**, a status line, the **Profile** submenu, **Active on** (one tick per output device), a **Profile for <output>** submenu per output, **Open AudioCurve…**, **Settings…** and **Quit AudioCurve**. The ear is filled while AudioCurve processes sound, an outline while it is paused or **Bypass (A/B)** is ticked, and crossed out when it is off or something is wrong.
- **Settings** (**Settings…** in the menu, or ⌘,):
  - **Process all sound in the background** (on by default): AudioCurve keeps processing with the window closed, and shows a Dock icon only while the window is open. Turned off, AudioCurve is an ordinary app: it starts with **Bypass (A/B)** ticked, processes the sound while you untick it, and quits when you close the window.
  - **Show in menu bar**: hides or shows the ear. Without it, open AudioCurve from its app icon to get to the window.
  - **Launch at login** (background mode only). A login launch keeps the window closed.
- **Active on:** AudioCurve only processes sound on the ticked outputs. For example, tick your headphones but not your hearing aids. On other outputs the sound plays as if AudioCurve were not running.
- **Window:** **Open AudioCurve…** shows the audiogram editor, the gain and spectrum views, the controls and the meters, with **Bypass (A/B)** at the top for comparing with and without AudioCurve. While AudioCurve is off, **AudioCurve on** is there too.
- **Other audio apps:** the Audio Unit works in hosts such as SoundSource, Audio Hijack or a DAW. It has its own saved profiles, separate from the app's: a profile you make in the app does not show up there, or the other way around. Do not use both on the same sound, since it is then processed twice. The app cannot warn about that; its warning only covers other copies of the app.

A typical setup:

1. Take the hearing test (**Hearing test…** in the window) with your headphones on, or enter your audiogram yourself, or start from a flat profile, and save it.
2. Pick a profile for each output under **Active on**.
3. Play something loud and press **Auto level**, or lower **Output level** until **Safety** stays near 0 dB.
4. Set the listening level with the Mac's own volume.

AudioCurve adds a little delay, about 8 ms in the DSP kernel, plus the audio device's buffering, which is not noticeable in video. If something goes wrong (permission denied, the plugin crashes, an output disappears), AudioCurve steps aside and the sound plays unprocessed.

### SoundSource shows “Audio Unit Error” after an update

SoundSource's background service can keep the old version of the plugin loaded.

1. Quit SoundSource completely.
2. If you're building from source, run `make install` in Terminal from the project root. Skip this step if you've already installed the new version.
3. Run `killall arkaudiod` in Terminal to stop SoundSource's background service.
4. Reopen SoundSource. If the error persists, try removing the AudioCurve effect and adding it again.

## Building

### macOS

Requirements:

- macOS 27 and the Command Line Tools (`xcode-select --install`: `swiftc`, `clang`, `codesign`, `lipo`). Xcode is not needed.
- Rust via [rustup](https://rustup.rs) (`curl https://sh.rustup.rs -sSf | sh`); the needed targets are added on demand.

```bash
make release                           # build/release/AudioCurve.app with the embedded AudioCurveAU.appex
make install                           # copy to /Applications and register the extension
```

The `Makefile` builds the app, the Rust/egui program in `desktop/`, with `cargo build --release`, and the Audio Unit extension from the Swift sources in `AU/` and `Packages/AudioCurveCore` with `swiftc` (Swift 6 language mode, macOS 27 deployment target), linked with the Rust DSP (`dsp/`) as a static library. It turns the String Catalogs into `.lproj` files (`scripts/xcstrings2strings.py` for the extension, `scripts/infoplist-strings.py` for the app's system audio prompt; the Xcode-only `xcstringstool` is not needed), and assembles and signs the bundles. The extension is signed with `AU/AudioCurveAU.entitlements`, because an AUv3 extension must run in the App Sandbox. `scripts/check-bundle.sh build/release/AudioCurve.app` checks the result. The version numbers come from `project.yml`, or from the command line (`make release MARKETING_VERSION=…`). The app says which version it was built as when started with `--version`.

Other targets and options:

| Command | What it does |
|---|---|
| `make release ARCHS="arm64 x86_64"` | Universal build for Apple silicon and Intel |
| `make release SIGN_IDENTITY="Developer ID Application: …"` | Sign with a Developer ID (hardened runtime, secure timestamp) instead of ad hoc |
| `make notarize SIGN_IDENTITY="…" NOTARY_PROFILE=<profile>` | Notarize and staple; create the profile once with `xcrun notarytool store-credentials` |
| `make uninstall` | Unregister the extension and remove the app from `/Applications` |
| `make test` | Run the Rust tests (`dsp/`, `core/`, `desktop/`), the Swift package tests and, on macOS, the Audio Unit tests (`AU/Tests/`) |
| `make screenshots` | Redraw the README screenshots in `docs/screenshots` (made-up audiogram and devices; your own profiles are not touched) |
| `make clean` | Remove `build/` |

An ad hoc signed build runs on the Mac that built it. To give it to other people, sign it with a Developer ID and notarize it.

After `make install`, `pluginkit -m -v | grep audiocurve` should list the extension in `/Applications`. If an Xcode build in DerivedData is also registered, macOS can pick either copy. Remove the one you do not want with `pluginkit -r <path to AudioCurveAU.appex>`.

To work on the extension in Xcode, `xcodegen generate` ([XcodeGen](https://github.com/yonaskolb/XcodeGen)) makes an Xcode project for it from `project.yml`. The macOS 27 SDK declares SwiftUI's `@State` as a macro, and its compiler plugin ships only with Xcode. The extension's views therefore use `@ViewState`, an alias of the `State` property wrapper (`AU/UI/ViewState.swift`). `make release` stops with an error if `@State` shows up again.

Run `docs/manual-test.md` for the checks that need ears and a real host.

### Linux

Requirements: PipeWire with WirePlumber (current Ubuntu, Debian and Fedora), and Rust via [rustup](https://rustup.rs). The build dependencies:

```bash
sudo apt install build-essential pkg-config clang libpipewire-0.3-dev libxkbcommon-dev libwayland-dev   # Ubuntu, Debian
sudo dnf install gcc pkgconf clang pipewire-devel libxkbcommon-devel wayland-devel                     # Fedora
```

```bash
cd desktop
cargo build --release                  # desktop/target/release/audiocurve
cargo run --release                    # or build and start it
```

Under X11 (or XWayland) the app also needs `libxkbcommon-x11` at runtime (`libxkbcommon-x11-0` on Ubuntu).

The packages (.deb, .rpm and AppImage in `build/linux/`) come from `make linux-packages` (`scripts/package-linux.sh`), which also needs `cargo install --locked cargo-deb@3.8.0 cargo-generate-rpm@0.21.1`. Releases are built on Debian 12, the oldest supported base, so they run on every target distribution; a package built on a newer distribution needs that distribution's glibc or newer.

Tests: `cargo test` in `dsp/`, `core/` and `desktop/`. The tests that use the session's PipeWire, tray and D-Bus run only with `AUDIOCURVE_HW_TESTS=1 cargo test -- --test-threads=1` in a desktop session, with AudioCurve not running; see `desktop/README.md`.

## Layout

| Path | What it is |
|---|---|
| `dsp/` | Rust DSP kernel behind a small C ABI: filterbank, WDRC, output budget, limiter, meters, spectrum, speech/music classifier |
| `core/` | Rust: platform-independent logic (prescription, hearing test, profiles, outputs, route state) |
| `desktop/` | The menu bar app (Rust and egui): model, interface, and the macOS backend (system audio capture, menu, login item) in `desktop/src/platform/macos/`; `desktop/macos/Info.plist` |
| `Packages/AudioCurveCore/` | Swift package used by the Audio Unit: C header, fitting rule (audiogram → band gains), profile storage, auto-level, hearing test records, the session state |
| `AU/` | The AUv3 extension: parameters, state and the SwiftUI interface |
| `docs/` | Design spec and manual test checklist |
| `App/AppIcon.icon` | App icon (Icon Composer, light and dark); the build uses `assets/AppIcon.icns`, a dark version of it, because the `.icon` needs Xcode's `actool` |
| `Makefile`, `scripts/` | The build |

## License

[MIT](LICENSE) © 2026 Patrik Lindefors
