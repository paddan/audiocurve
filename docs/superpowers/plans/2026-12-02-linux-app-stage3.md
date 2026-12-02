# Linux app, stage 3: AppImage, .deb and .rpm — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every tagged release carries an x86_64 AppImage, .deb and .rpm of the Linux app next to the macOS zip, and each package installs and starts on the target distributions.

**Architecture:**
- The desktop identity (desktop entry, hicolor icons, AppStream metainfo) lives in `packaging/linux/` and is shared by all three formats.
- One script, `scripts/package-linux.sh`, builds the release binary once and turns it into the three packages under `build/linux/`. It runs the same way in CI and in a local Debian 12 container (`podman`/`docker`).
- `release.yml` gets a Linux build job in a `debian:12` container. The release itself moves to a final job that collects the macOS and Linux artifacts.

**Tech Stack:** `cargo-deb` 3, `cargo-generate-rpm` 0.16, `appimagetool` (continuous release, pinned by sha256), `desktop-file-utils`, `appstream`, GitHub Actions containers.

**Spec:** `docs/superpowers/specs/2026-11-28-linux-app-design.md`, section "Packaging", step 1. Stages 1 and 2 (`docs/superpowers/plans/2026-11-28-linux-app-stage1.md`, `…-stage2.md`) are done on `feat/linux-stage2`.

## Global Constraints

- x86_64 only (spec: "x86_64 first").
- Built on Debian 12 (glibc 2.36, PipeWire 0.3.65): the oldest base. Ubuntu 22.04 is too old for the `pipewire` crate (changed 2026-12-02, recorded in the spec).
- The .deb and .rpm depend on `libpipewire-0.3` (spec). The AppImage does not bundle PipeWire, Mesa, Vulkan, Wayland or X11 libraries: they come from the system.
- App id everywhere: `se.lindefors.audiocurve` (the window's Wayland app id, the D-Bus name, the desktop file and icon names, the metainfo id). Binary: `/usr/bin/audiocurve`.
- The version comes from `MARKETING_VERSION` in `project.yml`, as for macOS; a tag `vX.Y.Z` overrides it in CI.
- No change to how the app behaves on macOS or Linux; `make test` passes on the Mac and CI passes after every task.
- No Linux code in `desktop/src/model/` or `desktop/src/ui/`.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

- **Launch at login from the AppImage.** The autostart entry must point at the `.AppImage` file, not the temporary mount (`$APPIMAGE`, already handled in `platform/linux/system.rs`). Check by hand in Task 3's manual step; the entry's contents are covered by `desktop/tests/autostart.rs`.
- **The window's icon and name in the dock or task bar on GNOME Wayland.** It is matched by app id to `se.lindefors.audiocurve.desktop`; a mismatch shows a generic icon. Test in Task 1 (the desktop file name, `StartupWMClass` and the winit app id agree).
- **A system without FUSE 2** (Ubuntu 24.04 by default) cannot mount the AppImage. The README says how (`--appimage-extract-and-run` or installing `libfuse2t64`). Task 5.
- **Installing the .deb on Ubuntu 24.04 and the .rpm on Fedora** resolves every dependency from the distribution's own repositories. Test in Task 2.
- **Upgrading over an older package** replaces the binary and keeps the user's profiles (they live in `~/.local/share` and `~/.config`, never in the package). Test in Task 2 (install twice with different versions).

---

### Task 1: Desktop identity files

**Files:**
- Create: `packaging/linux/se.lindefors.audiocurve.desktop`
- Create: `packaging/linux/se.lindefors.audiocurve.metainfo.xml`
- Create: `packaging/linux/icons/hicolor/{16x16,32x32,64x64,128x128,256x256,512x512}/apps/se.lindefors.audiocurve.png`
- Create: `scripts/check-linux-identity.sh`
- Modify: `desktop/src/platform/autostart.rs` (`Icon=se.lindefors.audiocurve`), `desktop/tests/autostart.rs`
- Modify: `.github/workflows/ci.yml` (run the check)

**Interfaces:**
- Produces: the files above at those paths; `scripts/check-linux-identity.sh` exits non-zero on any failed check.

- [ ] **Step 1:** In `desktop/tests/autostart.rs`, assert that `desktop_entry` contains `Icon=se.lindefors.audiocurve\n`. Run `cd desktop && cargo test --test autostart`; expect FAIL (it says `Icon=audiocurve`).
- [ ] **Step 2:** Change the icon name in `desktop_entry`. Run the test; expect PASS.
- [ ] **Step 3:** Write the desktop entry: `Name=AudioCurve`, `GenericName=Hearing compensation`, `Comment=Hearing compensation for all sound on the computer` (same as the autostart entry), `Exec=audiocurve`, `Icon=se.lindefors.audiocurve`, `Terminal=false`, `Type=Application`, `Categories=AudioVideo;Audio;Accessibility;`, `StartupWMClass=se.lindefors.audiocurve`, `SingleMainWindow=true`, and `Comment[sv]` etc. for the seven languages from the catalog's existing translation of that sentence if present, otherwise English only.
- [ ] **Step 4:** Write the metainfo: `<component type="desktop-application">`, id `se.lindefors.audiocurve`, `metadata_license` CC0-1.0, `project_license` MIT (LICENSE), name, summary (the comment above), a description of two short paragraphs taken from the README's opening, `launchable type="desktop-id"`, `url type="homepage"` to the GitHub repository, `content_rating type="oars-1.1"`, one `<release>` for the current `MARKETING_VERSION`, and screenshots pointing at the raw GitHub URLs of `docs/screenshots/gain-light.png` and `audiogram-light.png`.
- [ ] **Step 5:** Make the PNGs from `assets/AppIcon.icns` once (`iconutil -c iconset`, then `sips -z` for 64 px), and commit them.
- [ ] **Step 6:** Write `scripts/check-linux-identity.sh`: `desktop-file-validate` on the desktop file, `appstreamcli validate --no-net` on the metainfo, every icon's pixel size matches its directory (`file`), and `grep` that `desktop/src/main.rs` contains `with_app_id("se.lindefors.audiocurve")` and the desktop file `StartupWMClass=se.lindefors.audiocurve`.
- [ ] **Step 7:** Add `desktop-file-utils appstream file` to CI's packages and a step `scripts/check-linux-identity.sh`. Run it in `podman run --rm -v $PWD:/w -w /w debian:12 …`; expect exit 0.
- [ ] **Step 8:** Commit.

### Task 2: The package script, .deb and .rpm

**Files:**
- Create: `scripts/package-linux.sh`
- Modify: `desktop/Cargo.toml` (`[package.metadata.deb]`, `[package.metadata.generate-rpm]`)
- Modify: `Makefile` (target `linux-packages`, Linux only)
- Modify: `.gitignore` if `build/linux/` is not already ignored

**Interfaces:**
- Consumes: Task 1's files.
- Produces: `scripts/package-linux.sh [VERSION]` → `build/linux/audiocurve_<VERSION>_amd64.deb`, `build/linux/audiocurve-<VERSION>-1.x86_64.rpm`, and a staged `build/linux/AppDir` (used by Task 3). It reads the version from `project.yml` when none is given, and fails unless run on x86_64 Linux.

- [ ] **Step 1:** Add the cargo-deb metadata: `name = "audiocurve"`, `maintainer` from the git author, `license-file`, `depends = "$auto, libpipewire-0.3-0"`, `section = "sound"`, `assets` mapping `target/release/audiocurve` → `usr/bin/`, the desktop file → `usr/share/applications/`, the metainfo → `usr/share/metainfo/`, each icon → `usr/share/icons/hicolor/<size>/apps/`, and `LICENSE` → `usr/share/doc/audiocurve/copyright`.
- [ ] **Step 2:** Add the generate-rpm metadata with the same assets, `requires = { pipewire-libs = "*" }` and `auto-req = "auto"`.
- [ ] **Step 3:** Write the script: `cargo build --release --locked` in `desktop/`, then `cargo deb --no-build --deb-version "$VERSION"` and `cargo generate-rpm --set-metadata "version = \"$VERSION\""`, moving the results to `build/linux/`; then stage the AppDir (`usr/bin`, `usr/share/...` as above) for Task 3.
- [ ] **Step 4:** Run it in a `debian:12` container on an x86_64 host (CI, or `podman run --platform linux/amd64` on the Mac, which is slow but works). Expect both files.
- [ ] **Step 5:** Smoke test, scripted as `scripts/test-linux-packages.sh` (used again by Tasks 3 and 4): in `ubuntu:24.04` and `debian:12`, `apt-get install -y ./audiocurve_*.deb` succeeds and `ldd /usr/bin/audiocurve` shows no `not found`; in `fedora:41`, `dnf install -y ./audiocurve-*.rpm` succeeds and the same `ldd` check passes; installing a second build with a higher version over the first succeeds in each. Expect all PASS.
- [ ] **Step 6:** Commit.

### Task 3: AppImage

**Files:**
- Modify: `scripts/package-linux.sh`
- Create: `packaging/linux/AppRun`

**Interfaces:**
- Consumes: Task 2's staged `build/linux/AppDir`.
- Produces: `build/linux/AudioCurve-<VERSION>-x86_64.AppImage`.

- [ ] **Step 1:** `AppRun`: a shell script that execs `"$APPDIR/usr/bin/audiocurve" "$@"`. Copy it, the desktop file and the 256 px icon to the AppDir root, as appimagetool requires.
- [ ] **Step 2:** Download `appimagetool-x86_64.AppImage` from a fixed release URL, check it against a sha256 written in the script, and run it with `--appimage-extract-and-run` (CI containers have no FUSE). Output name as above.
- [ ] **Step 3:** Smoke test, added to `scripts/test-linux-packages.sh`: in `ubuntu:24.04`, `./AudioCurve-*.AppImage --appimage-extract` succeeds and `ldd squashfs-root/usr/bin/audiocurve` shows no `not found`. Expect PASS.
- [ ] **Step 4 (manual, on the VM):** Start the AppImage, tick **Launch at login**, and check that `~/.config/autostart/audiocurve.desktop` has `Exec="<path to the .AppImage>" --login-item`. Log out and in; the ear appears.
- [ ] **Step 5:** Commit.

### Task 4: Release workflow

**Files:**
- Modify: `.github/workflows/release.yml`

**Interfaces:**
- Consumes: `scripts/package-linux.sh`, `scripts/test-linux-packages.sh`.
- Produces: a release with `AudioCurve-<v>-macos-arm64.zip`, the AppImage, .deb and .rpm, and a `.sha256` for each.

- [ ] **Step 1:** Split the existing job: `macos` keeps the build, signing and the zip artifact but no longer publishes.
- [ ] **Step 2:** Add `linux` on `ubuntu-latest` with `container: debian:12`: install the build packages (as CI), Rust, `cargo-deb` and `cargo-generate-rpm` at pinned versions; run the tests, `scripts/package-linux.sh "$version"`, `sha256sum` each file, and upload the four files and their sums as one artifact.
- [ ] **Step 3:** Add `linux-smoke` on `ubuntu-latest` (needs `linux`, uses Docker): download the artifact and run `scripts/test-linux-packages.sh`.
- [ ] **Step 4:** Add `publish` (needs `macos`, `linux`, `linux-smoke`; only on `refs/tags/v*`): download both artifacts and `gh release create` with all files. The notes say macOS 27 on Apple silicon, and Linux x86_64 with PipeWire (Debian 12, Ubuntu 24.04, Fedora 40 or newer).
- [ ] **Step 5:** Run the workflow by hand (`workflow_dispatch`) on the branch; expect the three build jobs green and the artifacts downloadable, and `publish` skipped.
- [ ] **Step 6:** Commit.

### Task 5: Documentation

**Files:**
- Modify: `README.md` (an "Installing on Linux" section), `docs/manual-test.md` (Linux packages)

- [ ] **Step 1:** README: which file for which distribution, `sudo apt install ./audiocurve_*.deb`, `sudo dnf install ./audiocurve-*.rpm`, the AppImage with `chmod +x`, and the FUSE 2 note (Ubuntu 24.04: `sudo apt install libfuse2t64`, or run with `--appimage-extract-and-run`). Requirements: PipeWire as the sound server, a tray (KDE, or GNOME with the AppIndicator extension).
- [ ] **Step 2:** `docs/manual-test.md`: install each package on the VM; the app shows in the application menu with its icon; the window's icon in the dock matches; uninstalling leaves the profiles in place.
- [ ] **Step 3:** Commit.
