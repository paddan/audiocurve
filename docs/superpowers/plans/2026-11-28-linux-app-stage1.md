# Linux app, stage 1: spike and port groundwork — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Answer the spec's open technical questions with a throwaway spike on Linux, and land everything in the shared code that does not depend on those answers: a Linux build in CI, tray availability, platform wording, the Linux font, and the pure default-sink policy.

**Architecture:** The spike runs in a scratch crate outside the workspace and leaves only a findings document. The groundwork goes into the existing crates: a `Wording` value and an `is_available` method on the platform traits, read by the model and passed to the UI; a platform-independent `platform::sink_policy` module with the decisions the PipeWire backend will need. macOS behaviour does not change.

**Tech Stack:** Rust 2024, eframe/egui 0.37 (wgpu), egui_kittest, GitHub Actions; for the spike only: `pipewire` (pipewire-rs), `ksni`.

**Spec:** `docs/superpowers/specs/2026-11-28-linux-app-design.md`

**This plan is stage 1 of 4.** The later plans are written after Task 1's findings:
- Stage 2: `platform/linux`, the `main.rs` Linux lifecycle and single instance.
- Stage 3: AppImage/.deb/.rpm and the release job.
- Stage 4: Flatpak and Flathub.

## Global Constraints

- No Linux code in `desktop/src/model/` or `desktop/src/ui/`. These modules get no `cfg(target_os = ...)` checks. Platform differences reach them only through `Platform`.
- macOS behaves exactly as before: same strings, same font, same menu. `make test` passes on the Mac after every task.
- PipeWire only. Supported desktops: KDE Plasma, Ubuntu's GNOME, Cinnamon and XFCE, on Wayland and X11. Vanilla GNOME is not a target.
- Linux-only dependencies go under `[target.'cfg(target_os = "linux")'.dependencies]`.
- Strings come in eight languages (en, sv, da, nb, fi, de, fr, es) in `desktop/strings/Localizable.xcstrings`. macOS keeps its strings word for word, and Linux gets its own variants. The user reviews the Swedish.
- Task 1 and the Linux CI need a Linux environment with PipeWire, such as a VM or a spare machine, with KDE Plasma or Ubuntu. Tasks 3–6 run on the Mac.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

- **The tray host disappears at runtime** (plasmashell restarts or crashes). The model must re-read `is_available` on every tick and the Settings toggle must follow it, not a value cached at start. Test in Task 3.
- **A saved "Show in menu bar: on" with no tray host.** The model must not overwrite the user's saved setting. It only hides and disables the toggle, so the icon comes back when a host appears. Test in Task 3.
- **A Linux variant missing a translation** would silently show English to, for example, a Swedish user. Test in Task 4.
- **The remembered default output is gone and no real sink remains.** `fallback_output` must return `None`, not AudioCurve's own sink. Test in Task 6.
- **The default changes to AudioCurve's own sink while no output is current** (at the very start of a route). This must not be read as switching to another output. Test in Task 6.

---

### Task 1: Spike on Linux (throwaway)

**Files:**
- Create (not committed): `~/spikes/audiocurve-linux/` on the Linux machine. It is a scratch Cargo crate that depends on `audiocurve-dsp` by path.
- Create (committed): `docs/superpowers/specs/2026-11-28-linux-spike-findings.md`

**Interfaces:**
- Produces: the findings document, which stage 2's plan is written from. Each question below gets an answer, the evidence (a command output, a measured number or a short code excerpt) and a recommendation.

The spike gets no tests and does not need to be robust. It answers:

- [ ] **Step 1: Hiding the window on Wayland.** Build a minimal eframe 0.37 app (features `wgpu`, `wayland`, `x11`) and try, on KDE Wayland and on X11:
  - `ViewportCommand::Visible(false)` and then `true`;
  - closing the root viewport while the event loop keeps running, then opening a window again;
  - `ViewportCommand::Minimized(true)`.

  Record which one gives "closing the window leaves no window, the process runs on, and a later request brings the window back", and on which backend.
- [ ] **Step 2: The loopback route.** With `pipewire-rs`:
  - Register a stereo f32 `Audio/Sink` named `audiocurve` with the description "AudioCurve". Play its input through `audiocurve_dsp`'s kernel to a chosen device using `target.object`, so the output side does not follow the default.
  - Try both two streams with a lock-free buffer and one `pw_filter`.
  - Measure the round-trip latency with `pw-top` or a loopback recording.
  - Write and restore `default.configured.audio.sink` in the `default` metadata.
  - `kill -9` the process and record what WirePlumber does with the streams and with the configured default.
  - Rebuild only the output side to another device while the sink stays, and check that playing streams stay on the sink.
- [ ] **Step 3: Output identity.** Run `pw-dump` with a USB or onboard card that has speakers and a headphone jack, and with Bluetooth headphones before and after switching A2DP ↔ HFP. Record which node and device properties stay the same, for example `device.name`, `api.bluez5.address` and the `Route` name or index. Record the uid format they support, which must be one output per pair of headphones and one per port.
- [ ] **Step 4: Volume.** Set and read channel volumes and mute on a real device through its `Route` param, as `wpctl set-volume` does. Then do the same on the AudioCurve sink and check how it can be mirrored to the device.
- [ ] **Step 5: Tray.** Build a `ksni` icon with a menu of check items, submenus and a separator, plus the left-click activate. Check it on KDE and Ubuntu GNOME. Detect `org.kde.StatusNotifierWatcher` and whether a host is registered (`IsStatusNotifierHostRegistered`), and watch the value change when plasmashell restarts.
- [ ] **Step 6: Write the findings** to `docs/superpowers/specs/2026-11-28-linux-spike-findings.md`, one section per step.
- [ ] **Step 7: Commit the findings only**

```bash
git add docs/superpowers/specs/2026-11-28-linux-spike-findings.md
git commit -m "docs: Linux spike findings (Wayland hiding, PipeWire loopback, identity, volume, tray)"
```

### Task 2: The workspace builds and tests on Linux, in CI

**Files:**
- Modify: `desktop/Cargo.toml` (Linux target section; move `signal-hook` to `[dependencies]`)
- Create: `.github/workflows/ci.yml`
- Modify: whichever `desktop/tests/*.rs` fail on Linux only because they depend on the macOS font or pixels (gate them with `#![cfg(target_os = "macos")]`, and name each one in the commit message)

**Interfaces:**
- Produces: a green Linux job that later tasks and stages rely on as the Linux build gate.

- [ ] **Step 1: Add the Linux target section** to `desktop/Cargo.toml`:

```toml
[target.'cfg(target_os = "linux")'.dependencies]
eframe = { version = "0.37", default-features = false, features = ["wgpu", "accesskit", "default_fonts", "wayland", "x11"] }
```

  Also move `signal-hook = "0.3"` from the macOS section to `[dependencies]`.
- [ ] **Step 2: Write `.github/workflows/ci.yml`.** It runs on `push` and `pull_request`, on `ubuntu-22.04`:
  - Install `pkg-config libxkbcommon-dev libwayland-dev mesa-vulkan-drivers`.
  - Run `cargo test` in `dsp`, `core` and `desktop`.
- [ ] **Step 3: Run it.** Push the branch and watch the job.

  Expected: all three crates build. Any test that fails only on Linux because of the SF font or pixel output gets the gate. Any other failure is a real bug and gets fixed here.
- [ ] **Step 4: Run `make test` on the Mac.** Expected: PASS.
- [ ] **Step 5: Commit**

```bash
git add desktop/Cargo.toml .github/workflows/ci.yml desktop/tests
git commit -m "ci: build and test dsp, core and desktop on Linux"
```

### Task 3: Tray availability

**Files:**
- Modify: `desktop/src/platform/mod.rs` (`Tray`)
- Modify: `desktop/src/platform/fake.rs` (`FakeState`, `FakeTray`, `FakeControl`)
- Modify: `desktop/src/model/app.rs` (`update_tray`, new accessors)
- Modify: `desktop/src/ui/settings.rs:91-103`
- Test: `desktop/tests/app_model.rs`, `desktop/tests/ui_hearing_settings.rs`

**Interfaces:**
- Produces:
  - `trait Tray { fn is_available(&self) -> bool { true } … }`, a default method so `MacTray` and `NoTray` are unchanged;
  - `FakeControl::set_tray_available(&self, on: bool)` (default true);
  - `AppModel::tray_available(&self) -> bool`, read fresh from the platform on every call;
  - `AppModel::tray_shown(&self) -> bool`, which is `settings.show_in_menu_bar && tray_available()`.

- [ ] **Step 1: Write the failing tests** in `desktop/tests/app_model.rs`:
  - `no_tray_host_hides_the_tray_but_keeps_the_saved_setting`: Start with `set_tray_available(false)`, tick, and assert `!control.tray_visible()`, `!m.tray_shown()` and `m.settings.show_in_menu_bar`. Then `set_tray_available(true)`, tick, and assert `control.tray_visible()`.
  - `a_tray_host_that_goes_away_hides_the_tray_on_the_next_tick`: Start available, tick, and assert visible. Then `set_tray_available(false)`, tick, and assert `!control.tray_visible()`.

  In `desktop/tests/ui_hearing_settings.rs`:
  - `settings_disables_the_menu_bar_toggle_without_a_tray_host`: With `set_tray_available(false)`, the Settings window shows the note `tr("This desktop shows no system tray icons.")`, and clicking the toggle leaves `m.settings.show_in_menu_bar` unchanged.
- [ ] **Step 2: Run them to make sure they fail.** Run: `cd desktop && cargo test --test app_model --test ui_hearing_settings`. Expected: FAIL (no `set_tray_available`).
- [ ] **Step 3: Implement.**
  - `update_tray` uses `tray_shown()` instead of `settings.show_in_menu_bar` in its `(menu, visible)` state tuple, so a change in availability is applied on the next tick.
  - The Settings toggle is wrapped in `ui.add_enabled(m.tray_available(), …)`. When unavailable it is followed by `explain(ui, tr("This desktop shows no system tray icons."))`.
  - Add that string to the catalog in all eight languages.
- [ ] **Step 4: Run the tests.** Run: `cd desktop && cargo test`. Expected: PASS, including `tests/i18n.rs`.
- [ ] **Step 5: Commit**

```bash
git add desktop/src/platform desktop/src/model/app.rs desktop/src/ui/settings.rs desktop/strings desktop/tests
git commit -m "feat: the tray reports whether the desktop can show it; Settings follows"
```

### Task 4: Platform wording

**Files:**
- Modify: `desktop/src/platform/mod.rs` (`Wording`, `Platform.wording`)
- Modify: `desktop/src/platform/macos/mod.rs` (`mac_platform`: `Wording::Mac`), `desktop/src/platform/fake.rs` (`fake()`: `Wording::Mac`)
- Create: `desktop/src/model/wording.rs` (and `pub mod wording;` in `model/mod.rs`)
- Modify: `desktop/src/model/app.rs` (`AppModel::wording`), `desktop/src/ui/settings.rs:82-103`, `desktop/src/ui/hearing_test.rs:124`
- Modify: `desktop/strings/Localizable.xcstrings`
- Test: `desktop/tests/i18n.rs`, `desktop/tests/ui_hearing_settings.rs`

**Interfaces:**
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Wording { Mac, Linux }` in `platform/mod.rs`;
  - `pub wording: Wording` on `Platform`;
  - `AppModel::wording(&self) -> Wording`;
  - in `model/wording.rs`: `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Text { BackgroundExplain, StopOtherSound, ShowInMenuBar, ReopenFromIcon }`, `impl Text { pub const ALL: [Text; 4] }`, and `pub fn source(w: Wording, t: Text) -> &'static str`, which returns the English source key for `tr`.

Copy (exact, English source keys):

| `Text` | `Wording::Mac` (unchanged) | `Wording::Linux` (new) |
|---|---|---|
| `BackgroundExplain` | AudioCurve keeps processing what your Mac plays when its window is closed. | AudioCurve keeps processing what your computer plays when its window is closed. |
| `StopOtherSound` | Stop other sound on the Mac. | Stop other sound on the computer. |
| `ShowInMenuBar` | Show in menu bar | Show in system tray |
| `ReopenFromIcon` | Open AudioCurve from its app icon to get back to the window. | Open AudioCurve from the application menu to get back to the window. |

"Open System Settings" (`model/menu.rs:77`) shows only when capture looks denied, which never happens on Linux, so it gets no variant. Before Step 3, search the catalog and the `tr`/`trf` calls once more for "Mac", "macOS", "Dock", "Finder" and "⌘". Add any other user-visible hit to the table and to `Text` in the same way.

- [ ] **Step 1: Write the failing tests.**

  In `desktop/tests/i18n.rs`:
  - `every_linux_wording_is_translated`: For each `t` in `Text::ALL` and each language in `NON_ENGLISH`, `value(source(Wording::Linux, t), lang)` is non-empty and differs from the English key.
  - `mac_wording_is_unchanged`: `source(Wording::Mac, Text::StopOtherSound) == "Stop other sound on the Mac."`, and the same for the other three.

  In `desktop/tests/ui_hearing_settings.rs`:
  - `linux_wording_shows_in_settings`: Build the fake platform with `platform.wording = Wording::Linux`. Settings shows `tr("Show in system tray")` and no `tr("Show in menu bar")`.
- [ ] **Step 2: Run them to make sure they fail.** Run: `cd desktop && cargo test --test i18n --test ui_hearing_settings`. Expected: FAIL (no `Wording`).
- [ ] **Step 3: Implement.**
  - The UI calls `tr(wording::source(m.wording(), Text::…))` at the four sites.
  - Add the Linux keys to the catalog in all eight languages. Each translation is the existing Mac translation with the Mac wording replaced by the language's word for computer, system tray or application menu.
- [ ] **Step 4: Run the tests.** Run: `cd desktop && cargo test`. Then `make screenshots` and `git status docs/screenshots`. Expected: PASS, and the screenshots are unchanged.
- [ ] **Step 5: Commit**

```bash
git add desktop/src desktop/strings desktop/tests
git commit -m "feat: platform wording, with Linux variants of the Mac strings"
```

Then show the user the Swedish strings for review.

### Task 5: Inter as the Linux font

**Files:**
- Create: `desktop/fonts/Inter-Regular.otf`, `desktop/fonts/OFL.txt` (from the Inter release, SIL Open Font License 1.1)
- Modify: `desktop/src/ui/theme.rs` (`apply`)
- Test: `desktop/src/ui/theme.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Produces: `fn font_definitions(sf: Option<Vec<u8>>) -> FontDefinitions` in `theme.rs`. `apply` calls it with `std::fs::read(SF_PATH).ok()`.

- [ ] **Step 1: Write the failing tests.**
  - `sf_comes_first_when_present`: `font_definitions(Some(bytes))` lists `"sf"` first in `FontFamily::Proportional`, and `"inter"` is not in that list.
  - `inter_comes_first_without_sf`: `font_definitions(None)` lists `"inter"` first.
- [ ] **Step 2: Run them to make sure they fail.** Run: `cd desktop && cargo test --lib theme`. Expected: FAIL.
- [ ] **Step 3: Implement.** Without SF, insert `include_bytes!("../../fonts/Inter-Regular.otf")` as `"inter"` at position 0 of `Proportional`.
- [ ] **Step 4: Run the tests.** Run: `cd desktop && cargo test`, then `make screenshots`. Expected: PASS, and the screenshots are unchanged on the Mac.
- [ ] **Step 5: Commit**

```bash
git add desktop/fonts desktop/src/ui/theme.rs
git commit -m "feat: Inter as the UI font where the SF font is missing"
```

### Task 6: Default-sink policy

**Files:**
- Create: `desktop/src/platform/sink_policy.rs`. It is not behind a `cfg`, so its tests run on the Mac and in Linux CI. Add `pub mod sink_policy;` to `platform/mod.rs`.
- Test: `desktop/tests/sink_policy.rs`

**Interfaces:**
- Produces, for stage 2's PipeWire backend:
  - `pub struct Sink { pub uid: String, pub priority: i64 }`
  - `pub fn fallback_output(ours: &str, remembered: Option<&str>, sinks: &[Sink]) -> Option<String>` (`ours` added after the final review: our own sink is filtered by the function, not only by the caller): the remembered uid if it is in `sinks`; otherwise the highest `priority`, with ties going to the lexically smallest uid; `None` when `sinks` is empty. `sinks` never contains AudioCurve's own sink (the caller filters it).
  - `pub enum DefaultChange { Ignore, Reassert, SwitchTo(String) }` (`Clone, Debug, PartialEq, Eq`)
  - `pub fn on_default_changed(ours: &str, new_default: &str, current: Option<&str>) -> DefaultChange`. `Ignore` when `new_default == ours`. `Reassert` when it equals `current`, meaning the user picked the output that is already being played to, so the app makes its sink the default again. Otherwise `SwitchTo(new_default)`.
  - `pub fn startup_restore(configured: Option<&str>, ours: &str, journal: Option<&str>) -> Option<String>`: `journal` when `configured == Some(ours)` and the journal holds a value different from `ours`; otherwise `None`.

- [ ] **Step 1: Write the failing tests**

```rust
use audiocurve_app::platform::sink_policy::*;

fn s(uid: &str, priority: i64) -> Sink { Sink { uid: uid.into(), priority } }

#[test]
fn falls_back_to_the_remembered_output_when_it_is_still_there() {
    assert_eq!(fallback_output(Some("hdmi"), &[s("jack", 1000), s("hdmi", 500)]), Some("hdmi".into()));
}

#[test]
fn falls_back_to_the_highest_priority_when_the_remembered_one_is_gone() {
    assert_eq!(fallback_output(Some("bt"), &[s("jack", 1000), s("hdmi", 500)]), Some("jack".into()));
    assert_eq!(fallback_output(None, &[s("b", 7), s("a", 7)]), Some("a".into()));
}

#[test]
fn no_real_output_left_means_no_fallback() {
    assert_eq!(fallback_output(Some("bt"), &[]), None);
}

#[test]
fn the_default_moving_to_our_sink_is_ignored_even_before_an_output_is_current() {
    assert_eq!(on_default_changed("audiocurve", "audiocurve", None), DefaultChange::Ignore);
}

#[test]
fn picking_the_current_output_reasserts_and_picking_another_switches() {
    assert_eq!(on_default_changed("audiocurve", "jack", Some("jack")), DefaultChange::Reassert);
    assert_eq!(on_default_changed("audiocurve", "bt", Some("jack")), DefaultChange::SwitchTo("bt".into()));
    assert_eq!(on_default_changed("audiocurve", "bt", None), DefaultChange::SwitchTo("bt".into()));
}

#[test]
fn a_stale_default_from_an_unclean_exit_is_restored_from_the_journal() {
    assert_eq!(startup_restore(Some("audiocurve"), "audiocurve", Some("jack")), Some("jack".into()));
    assert_eq!(startup_restore(Some("jack"), "audiocurve", Some("hdmi")), None);
    assert_eq!(startup_restore(Some("audiocurve"), "audiocurve", None), None);
    assert_eq!(startup_restore(Some("audiocurve"), "audiocurve", Some("audiocurve")), None);
}
```

- [ ] **Step 2: Run them to make sure they fail.** Run: `cd desktop && cargo test --test sink_policy`. Expected: FAIL (module missing).
- [ ] **Step 3: Implement the three functions** in `desktop/src/platform/sink_policy.rs` with the signatures above.
- [ ] **Step 4: Run the tests.** Run: `cd desktop && cargo test --test sink_policy`. Expected: PASS.
- [ ] **Step 5: Commit**

```bash
git add desktop/src/platform desktop/tests/sink_policy.rs
git commit -m "feat: default-sink policy for the Linux route (fallback, default changes, startup restore)"
```
