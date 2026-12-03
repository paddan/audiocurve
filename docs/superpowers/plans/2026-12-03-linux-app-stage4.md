# Linux app, stage 4: Flatpak and Flathub — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** AudioCurve builds as a Flatpak from the repository, works inside the sandbox (route, default output, volume, tray, single instance, launch at login), passes the Flathub linter, and a submission to Flathub is ready for the user to open.

**Architecture:**
- The manifest lives in `packaging/flatpak/` with a `type: dir` source for local and CI builds; `scripts/flathub-manifest.sh <tag>` turns it into the Flathub copy with a `type: git` source pinned to the tag's commit.
- Cargo dependencies are vendored for the offline Flatpak build through a generated `packaging/flatpak/cargo-sources.json`, kept in step with `desktop/Cargo.lock` by CI.
- The app detects the sandbox from `FLATPAK_ID` (spec: "the implementation is picked at runtime from `FLATPAK_ID`"). Inside it, launch at login goes through the Background portal and the tray registers without a well-known D-Bus name. Everything else is the stage 2 code unchanged.
- One install script places the binary, desktop entry, metainfo and icons under a prefix; the AppDir (stage 3) and the Flatpak (`/app`) both use it.

**Tech Stack:** `flatpak-builder`, `org.freedesktop.Platform`/`Sdk` 25.08, `org.freedesktop.Sdk.Extension.rust-stable`, `flatpak-cargo-generator.py` (flatpak-builder-tools, pinned by commit), `flatpak-builder-lint` (`org.flatpak.Builder`), xdg-desktop-portal Background, `zbus` 5 (already a dependency), `ksni` 0.3.8.

**Spec:** `docs/superpowers/specs/2026-11-28-linux-app-design.md`, section "Packaging", step 2, and "System (`LinuxSystem`)". Stages 1–3 (`docs/superpowers/plans/2026-11-28-linux-app-stage1.md`, `…-stage2.md`, `2026-12-02-linux-app-stage3.md`) are done on `feat/linux-stage2`.

## Global Constraints

- App id `se.lindefors.audiocurve`, unchanged (Flatpak id = desktop file = icon names = metainfo id = Wayland app id = single-instance D-Bus name).
- `finish-args`, exactly: `--share=ipc`, `--socket=wayland`, `--socket=fallback-x11`, `--device=dri`, `--filesystem=xdg-run/pipewire-0`, `--talk-name=org.kde.StatusNotifierWatcher`. Owning `se.lindefors.audiocurve` needs no argument (Flatpak lets an app own its own id); the portals need none. No `--socket=pulseaudio`, no `--filesystem=home`, no `--talk-name=org.freedesktop.Flatpak`, no network.
- The manifest is architecture-independent: Flathub builds x86_64 and aarch64. The VM (aarch64) builds and runs it natively.
- The build is offline (`cargo --offline … --locked`), as Flathub requires.
- Outside Flatpak (macOS, the .deb/.rpm/AppImage) nothing changes: the XDG autostart file, the tray's well-known name and every path stay as they are. `make test` passes on the Mac and CI passes after every task.
- No Linux code in `desktop/src/model/` or `desktop/src/ui/`.
- Opening the Flathub pull request is the user's step (their GitHub account; outward-facing). The plan prepares it.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

- **PipeWire permissions inside the sandbox.** WirePlumber gives Flatpak clients restricted permissions unless the client says it is a manager (`media.category = Manager`). If restricted, the sink can be created but writing the `default` metadata or a device's `Route` param fails, and AudioCurve silently stops taking over the output. Checked on the VM in Task 2; the fix (the context property) is Task 2 Step 3.
- **Launch at login state after the user turns it off elsewhere.** The portal cannot be asked whether autostart is on, so the app remembers its own last answer. If the user removes it in GNOME's "Background apps" settings, the checkbox stays ticked until toggled. Accepted; written in the README. Test that toggling off then on calls the portal both times (Task 3).
- **The portal refuses or is missing** (a desktop without xdg-desktop-portal, or the user says no on KDE). `set_launch_at_login` returns `Err` and the checkbox stays as it was; nothing is written. Test in Task 3 with the pure response-decoding function.
- **`cargo-sources.json` drifting from `Cargo.lock`.** A dependency bump without regenerating it breaks the Flathub build only. CI regenerates and diffs it (Task 4).
- **Profiles are not shared between the Flatpak and the .deb/AppImage** (the sandbox's `XDG_DATA_HOME` is `~/.var/app/se.lindefors.audiocurve/data`). Documented, not migrated (Task 5).

---

### Task 1: The manifest and a local build

**Files:**
- Create: `packaging/linux/install-data.sh`
- Create: `packaging/flatpak/se.lindefors.audiocurve.yml`
- Create: `packaging/flatpak/cargo-sources.json` (generated)
- Create: `scripts/flatpak-cargo-sources.sh`
- Modify: `scripts/package-linux.sh` (AppDir staging uses `install-data.sh`)
- Modify: `Makefile` (`flatpak` target), `.gitignore` (`build/flatpak/`, `.flatpak-builder/`)

**Interfaces:**
- Produces: `packaging/linux/install-data.sh BINARY PREFIX` installs `BINARY` to `PREFIX/bin/audiocurve`, the desktop file to `PREFIX/share/applications/se.lindefors.audiocurve.desktop`, the metainfo to `PREFIX/share/metainfo/se.lindefors.audiocurve.metainfo.xml`, and each icon to `PREFIX/share/icons/hicolor/<size>/apps/`. `scripts/flatpak-cargo-sources.sh` rewrites `packaging/flatpak/cargo-sources.json` from `desktop/Cargo.lock`. `make flatpak` builds and installs the app for the current user.

- [ ] **Step 1:** Write `install-data.sh` and switch the AppDir staging in `package-linux.sh` to `install-data.sh desktop/target/release/audiocurve "$APPDIR/usr"`. The metainfo's installed name changes from `.appdata.xml` to `.metainfo.xml` (the current AppStream name; appimagetool accepts both). Run `scripts/test-linux-packages.sh` in the stage 3 way (CI or `podman --platform linux/amd64`); expect PASS.
- [ ] **Step 2:** Write `scripts/flatpak-cargo-sources.sh`: download `flatpak-cargo-generator.py` from `flatpak/flatpak-builder-tools` at a fixed commit, check a sha256 written in the script, run it with `python3 -I` on `desktop/Cargo.lock` (it needs `aiohttp` and `tomlkit`; the script says so and exits 1 without them), output `packaging/flatpak/cargo-sources.json`. Run it; expect the file, with one entry per crate in the lock file.
- [ ] **Step 3:** Write the manifest: `id: se.lindefors.audiocurve`, `runtime: org.freedesktop.Platform`, `runtime-version: '25.08'`, `sdk: org.freedesktop.Sdk`, `sdk-extensions: [org.freedesktop.Sdk.Extension.rust-stable]`, `command: audiocurve`, the `finish-args` from Global Constraints, one module `audiocurve` with `buildsystem: simple`, `build-options` (`append-path: /usr/lib/sdk/rust-stable/bin`, `env: CARGO_HOME: /run/build/audiocurve/cargo`), sources `type: dir, path: ../.., skip: [.git, .worktrees, build, desktop/target, core/target, dsp/target, .flatpak-builder]` and `cargo-sources.json` (the `dir` source between the comment lines `# source:begin` and `# source:end`, for Task 4), and build commands `cargo --offline fetch --manifest-path desktop/Cargo.toml`, `cargo --offline build --release --locked --manifest-path desktop/Cargo.toml`, `packaging/linux/install-data.sh desktop/target/release/audiocurve /app`.
- [ ] **Step 4:** `Makefile` target `flatpak`: `flatpak-builder --user --install --force-clean --install-deps-from=flathub build/flatpak packaging/flatpak/se.lindefors.audiocurve.yml`.
- [ ] **Step 5 (VM):** rsync the tree to the VM, `flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`, `make flatpak`. Expect the build to finish (it needs `libclang` and the PipeWire headers from the SDK for `pipewire-sys`; if either is missing, add a module for it and note why) and `flatpak run se.lindefors.audiocurve` to open the window. Check free disk space first (the VM filled at 42 GB once; the SDK and Rust extension take about 4 GB).
- [ ] **Step 6:** Commit.

### Task 2: PipeWire inside the sandbox

**Files:**
- Modify: `desktop/src/platform/linux/pw.rs` (context properties, only if Step 2 fails)
- Modify: `docs/superpowers/specs/2026-11-28-linux-app-design.md` (record the finding)

**Interfaces:**
- Consumes: the installed Flatpak from Task 1.

- [ ] **Step 1 (VM, manual with the user):** stop any running AudioCurve, start `flatpak run se.lindefors.audiocurve`, turn processing on. From the host check: `wpctl status` shows the "AudioCurve" sink and it is the default; sound from Firefox goes through it (the meter moves, the curve is audible); the volume keys change the real device's volume (`wpctl get-volume` on the device); a hearing-test tone plays; turning processing off restores the previous default. Record each result.
- [ ] **Step 2:** If all pass, go to Step 4. If the sink appears but the default does not move, or the volume does not pass through, run with `PIPEWIRE_DEBUG=3` and look for permission errors (`EACCES`/`-13`) on the metadata or the device node.
- [ ] **Step 3 (only on a permission failure):** in `pw.rs`, create the context with properties `media.category = "Manager"` when `FLATPAK_ID` is set (WirePlumber's access rules give Flatpak managers full permissions), using `crate::platform::autostart::in_flatpak` (add it now as Task 3's Interfaces define it, with its test from Task 3 Step 1). Rebuild with `make flatpak`, repeat Step 1; expect all PASS.
- [ ] **Step 4:** Record the result in the spec under "Packaging", step 2 (what the sandbox allowed, and the property if it was needed). Commit.

### Task 3: Launch at login through the Background portal, and the tray in the sandbox

**Files:**
- Modify: `desktop/src/platform/autostart.rs` (pure helpers)
- Create: `desktop/src/platform/linux/portal.rs`
- Modify: `desktop/src/platform/linux/system.rs`, `desktop/src/platform/linux/mod.rs`, `desktop/src/platform/linux/tray.rs`
- Test: `desktop/tests/autostart.rs`

**Interfaces:**
- Produces, in `platform/autostart.rs` (pure, tested everywhere):
  - `pub fn in_flatpak(env: impl Fn(&str) -> Option<String>) -> bool` — `FLATPAK_ID` set and non-empty.
  - `pub fn portal_marker_path(env: impl Fn(&str) -> Option<String>) -> PathBuf` — `$XDG_CONFIG_HOME/audiocurve/launch-at-login` (absolute `XDG_CONFIG_HOME` only), else `~/.config/audiocurve/launch-at-login`; same fallback rule as `autostart_path`.
  - `pub const LOGIN_COMMAND: [&str; 2] = ["audiocurve", "--login-item"]`.
  - `pub fn background_outcome(response: u32, autostart: Option<bool>, wanted: bool) -> Result<(), String>` — `Ok` only for response 0 with `autostart == Some(wanted)`; response 1 → `Err("the request was declined")`; anything else → `Err("the request did not complete")`; response 0 with a different or missing `autostart` → `Err("the desktop did not allow launch at login")`.
- Produces, in `platform/linux/portal.rs`: `pub fn request_background(autostart: bool) -> Result<(), String>` — calls `org.freedesktop.portal.Background.RequestBackground` on `org.freedesktop.portal.Desktop` at `/org/freedesktop/portal/desktop` with parent window `""` and options `handle_token`, `reason` ("Start AudioCurve at login so hearing compensation is on from the start."), `autostart`, `commandline` (`LOGIN_COMMAND`), `dbus-activatable: false`; subscribes to `org.freedesktop.portal.Request.Response` on the predicted handle path before the call; waits at most 120 s; decodes with `background_outcome`.
- Produces: `LinuxSystem::new() -> LinuxSystem` choosing XDG or portal from `in_flatpak`; `linux_platform` uses it.

- [ ] **Step 1:** In `desktop/tests/autostart.rs` write `in_flatpak_reads_flatpak_id` (set → true, unset or `""` → false), `portal_marker_follows_xdg_config_home` (`/x/cfg` → `/x/cfg/audiocurve/launch-at-login`; relative `XDG_CONFIG_HOME` → `$HOME/.config/audiocurve/launch-at-login`), `login_command_starts_hidden` (`LOGIN_COMMAND == ["audiocurve", "--login-item"]`), and `background_outcome_*` covering: `(0, Some(true), true)` → Ok; `(0, Some(false), false)` → Ok; `(0, Some(false), true)` → Err; `(0, None, true)` → Err; `(1, None, true)` → Err containing "declined"; `(2, None, false)` → Err. Run `cd desktop && cargo test --test autostart`; expect FAIL (not defined).
- [ ] **Step 2:** Implement the four items in `autostart.rs`. Run the tests; expect PASS.
- [ ] **Step 3:** Write `portal.rs` with `zbus::blocking` (the handle path is `/org/freedesktop/portal/desktop/request/<sender>/<token>`, `<sender>` being the connection's unique name without `:` and with `.` → `_`).
- [ ] **Step 4:** `LinuxSystem` becomes a struct with the chosen kind. Portal kind: `launch_at_login` = marker file exists; `set_launch_at_login(on)` calls `request_background(on)` and only on `Ok` creates or removes the marker; on `Err` returns it unchanged. XDG kind: today's code. `linux_platform` calls `LinuxSystem::new()`.
- [ ] **Step 5:** In `tray.rs`, spawn the item with `.disable_dbus_name(in_flatpak(...))` (the sandbox may not own `org.kde.StatusNotifierItem-<pid>-<n>`, and pids inside it collide), keeping `assume_sni_available(true)`.
- [ ] **Step 6:** `cd desktop && cargo test && cargo clippy --all-targets -- -D warnings` on the Mac and on the VM; expect PASS.
- [ ] **Step 7 (VM, manual with the user):** `make flatpak`, start it. The tray icon appears (GNOME with AppIndicator) and its menu works; a second `flatpak run se.lindefors.audiocurve` shows the running window and exits; ticking **Launch at login** writes `~/.config/autostart/se.lindefors.audiocurve.desktop` on the host with `--login-item`; after logging out and in, the ear appears and no window opens; unticking removes that file. The window's icon in the dock is AudioCurve's.
- [ ] **Step 8:** Commit.

### Task 4: CI and the Flathub manifest

**Files:**
- Create: `scripts/flathub-manifest.sh`
- Modify: `.github/workflows/ci.yml` (a `flatpak` job)
- Modify: `packaging/linux/se.lindefors.audiocurve.metainfo.xml` (whatever the linter asks)

**Interfaces:**
- Consumes: Task 1's manifest and `scripts/flatpak-cargo-sources.sh`.
- Produces: `scripts/flathub-manifest.sh TAG OUTDIR` writes `OUTDIR/se.lindefors.audiocurve.yml` (the repository manifest with the `type: dir` source replaced by `type: git, url: https://github.com/paddan/audiocurve.git, tag: TAG, commit: <git rev-parse TAG^{commit}>`) and copies `cargo-sources.json` next to it. Exits 1 if `TAG` does not exist.

- [ ] **Step 1:** Write `flathub-manifest.sh` (`yq` is not assumed: replace the block between Task 1's `# source:begin` and `# source:end` comment lines). Run it with an existing tag; expect a manifest whose only difference from the repository one is that block.
- [ ] **Step 2:** Add the CI job `flatpak` on `ubuntu-latest` with `container: ghcr.io/flathub-infra/flatpak-github-actions:freedesktop-25.08` and `options: --privileged`: run `scripts/flatpak-cargo-sources.sh` and fail on `git diff --exit-code packaging/flatpak/cargo-sources.json`; build with `flathub-infra/flatpak-github-actions/flatpak-builder` (pinned to a commit) and `bundle: audiocurve.flatpak`; then `flatpak install -y flathub org.flatpak.Builder` and run `flatpak run --command=flatpak-builder-lint org.flatpak.Builder` on `manifest packaging/flatpak/se.lindefors.audiocurve.yml` and on `repo repo`.
- [ ] **Step 3:** Push and fix what the linter reports. Expected: the metainfo needs `<branding>` (a light and a dark accent colour), captions on the screenshots, and screenshot URLs pinned to a tag rather than `master`. Re-run `scripts/check-linux-identity.sh` after each metainfo change; expect exit 0.
- [ ] **Step 4:** Expect the `flatpak` job green, the bundle artifact downloadable, and both lint runs without errors. Commit.

### Task 5: Documentation and the Flathub submission

**Files:**
- Modify: `README.md`, `docs/manual-test.md`
- Create: `packaging/flatpak/README.md` (how to update the Flathub repository on a release)

- [ ] **Step 1:** README: installing from Flathub (`flatpak install flathub se.lindefors.audiocurve`), that the Flatpak keeps its profiles in `~/.var/app/se.lindefors.audiocurve/` (not shared with the .deb, .rpm or AppImage, so use one), that launch at login can be turned off in the desktop's background-apps settings too but the checkbox only learns of it when toggled.
- [ ] **Step 2:** `docs/manual-test.md`, under "Linux packages": the Flatpak checks from Task 2 Step 1 and Task 3 Step 7.
- [ ] **Step 3:** `packaging/flatpak/README.md`: on each release tag, run `scripts/flathub-manifest.sh vX.Y.Z <checkout of flathub/se.lindefors.audiocurve>`, add a `<release>` to the metainfo before tagging, open a pull request there.
- [ ] **Step 4:** Commit.
- [ ] **Step 5 (the user):** Before submitting, confirm that you control `lindefors.se` (Flathub requires the app id's domain to be the developer's; verification is a file at `https://lindefors.se/.well-known/org.flathub.VerifiedApps.txt`). Then tag a release, run `scripts/flathub-manifest.sh <tag> <dir>`, and open the new-app pull request against `flathub/flathub` (base branch `new-pr`) with those two files. The reviewers will ask about `xdg-run/pipewire-0` and the StatusNotifierWatcher name; the answer is the spec's: AudioCurve is a system-wide equalizer like EasyEffects, which ships on Flathub with the same permission.
