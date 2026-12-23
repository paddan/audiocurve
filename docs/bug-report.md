# AudioCurve bug report

**Recommendation — hold the release until findings 1–5 pass regression tests.** A bypass transition exceeded the configured ceiling by 19.55 dB. The hearing test showed headphones but raised the simulated speakers to maximum. Two separate actions overwrote saved profiles, and an output switch carried buffered sound onto the new device.

| Severity | Reproduced | Partially reproduced | Code review only | Total |
| --- | ---: | ---: | ---: | ---: |
| [Critical](#critical) | 5 | 0 | 0 | 5 |
| [Major](#major) | 11 | 2 | 8 | 21 |
| [Minor](#minor) | 5 | 0 | 3 | 8 |
| **Total** | **21** | **2** | **11** | **34** |

## Test conditions

- **Revision** — `7440e6032af0c043d4e770afad4c2ef59c68d9bd` on `master`, 22 December 2026. All findings refer to this checkout.
- **Environment** — macOS 27.3 (26C62), arm64, Rust 1.99.1, Swift 6.4.4. The Audio Unit (AU) ran in-process with memory buffers and a temporary profile store.
- **Existing tests** — `make test` reported 682 passes across DSP (120), core (190), desktop (249) and Swift (123). Hardware tests were disabled. Some return early and count as passes. The separately run release benchmark passed.
- **Additional checks** — 18 Rust and 5 AU assertions failed. Multiple checks cover the same defect. Two Rust probes collected observations about volume retries and file compatibility. The five DSP checks also failed against the optimized release library.
- **Evidence** — *Reproduced* means the behavior was observed in a test, file readback or build dry run. *Partial* identifies the part actually tested. *Code review* describes a path that still needs a runtime test. There was no live PipeWire session, external AU host or physical playback.

> **Use simulated outputs and disposable profiles for these steps.** The hearing test can set hardware volume to maximum. Use the [fake desktop platform](../desktop/src/platform/fake.rs), temporary stores and offline rendering. Do not use real headphones, speakers or personal profiles to reproduce these failures.

## Critical

### 1. The limiter releases before the bypass fade ends

**Reproduced in debug and release.** A single pulse reached −0.45 dBFS with a −20 dBFS ceiling. This breaks the [documented guarantee during the 50 ms fade](../README.md#L68).

1. Create a 48 kHz stereo kernel with unity parameters, limiter enabled and a −20 dBFS ceiling. Render one silent block.
2. Set `active = 0`. Count frames from this change, starting at zero. Feed silence with a single 0.95 impulse on both channels at frame 2,254.
3. Render in 480-frame blocks and inspect output frame 2,654. Repeat with the host bypass flag and different block sizes.

| Block size at 48 kHz | Amplitude at frame 2,654 | Expected maximum |
| --- | ---: | ---: |
| 128 or 512 | 0.097724 | 0.100000 |
| 240, 480, 600 or 800 | 0.949604 | 0.100000 |

The same failure occurred with 10 ms blocks at 44.1, 88.2, 96 and 192 kHz. To reproduce at another rate, place the impulse at `round(0.050 × rate) − 2 − round(0.003 × rate)` and inspect the output one reported kernel latency later.

**Fix and verify.** The [kernel](../dsp/src/kernel.rs#L485) chooses protection for a whole block. The [limiter](../dsp/src/limiter.rs#L333) applies the current clamp to a sample 16 frames earlier. Carry each sample's protection decision through that delay. Sweep the pulse across the [last mixed frame](../dsp/tests/sample_rates.rs#L164) and assert the ceiling for both bypass controls.

### 2. Start can raise the speakers to maximum while the screen shows headphones

**Reproduced with simulated devices and the rendered egui view.**

1. Start a hearing test on AirPods Pro. Change the default output to Mac Studio Speakers.
2. Let the interrupted test return to its introduction. Check the output label and whether Start is enabled.
3. Press Start again and inspect the fake platform's volume log.

**Actual.** The header still read `Output: AirPods Pro`. Start was enabled. The log showed `max:airpods → restore:airpods → max:speakers`. The second Start triggered the speaker volume change.

**Expected.** The introduction must identify the device whose volume will change. If the device changes between display and Start, stop and show the new device before allowing the test to continue.

**Fix and verify.** The [header](../desktop/src/ui/hearing_test.rs#L57) prefers the previous test device. [Stopping](../desktop/src/model/hearing.rs#L556) retains it while [starting](../desktop/src/model/hearing.rs#L379) uses the current output. Clear stale device choices, bind Start to the displayed device ID and test both switching and disconnecting in [the hearing UI tests](../desktop/tests/ui_hearing_settings.rs).

### 3. Saving a restored AU session overwrites an unrelated profile

**Reproduced with a temporary store, verified on disk.**

1. Save a flat profile A and make it the working copy. Instantiate the AU.
2. Restore `fullState` with a different profile B, setting `leftTrimDB[3] = 15` and supplying no source ID.
3. Open the plug-in view model, invoke ordinary Save and reload A by its original ID.

**Actual.** Save returned true. A now contained B's changes. [Initialization](../AU/AudioCurveAudioUnit.swift#L103) took A's ID from the working copy. [State restoration](../AU/AudioCurveAudioUnit.swift#L485) replaced the curve but retained that ID, which [Save](../AU/PluginViewModel.swift#L297) used as its destination.

**Expected.** A must remain unchanged. Restore a verified source ID together with the curve, or clear the source and offer Save As. Test restoration both before and after the editor opens, including an empty host state.

### 4. A drag started on one profile silently edits another

**Reproduced with simulated output changes, verified on disk.**

1. Assign flat profiles A and B to two different outputs. Select A's output.
2. Start dragging the left 1 kHz point at 0 dB HL. Switch to B's output while the pointer is down.
3. Continue to 40 dB HL, switch back to A and read B from disk without invoking Save.

**Actual.** B's left 1 kHz threshold was 40 dB HL. [Loading a profile](../desktop/src/model/editor.rs#L139) clears the selection but retains the [drag state](../desktop/src/model/editing_input.rs#L446). The next output switch [writes the change](../desktop/src/model/app.rs#L752).

**Expected.** B must remain at 0 dB HL. Cancel gestures when the edited profile changes and reject movement from a previous gesture. Cover both audiogram and gain drags in [the input tests](../desktop/tests/editing_input.rs).

### 5. A new output can play buffered audio above its own ceiling

**Reproduced with two simulated 48 kHz outputs.** This case requires the first output to stop requesting audio before its buffers drain.

1. Give A a −1 dBFS ceiling and B a −20 dBFS ceiling. Render a 512-frame block on A with an impulse of 0.90 at frame 180.
2. Switch to B. Advance the model past the 200 ms route delay without further audio callbacks.
3. Feed B 1,024 silent frames and measure the output peak.

**Actual.** A received B's parameters while A was still running. B then emitted a peak of 0.389400 (−8.19 dBFS) from the previous stream. B's ceiling was 0.100000.

**Expected.** B must begin silent. Keep A's settings until teardown and start B with its own clean DSP state. The [model](../desktop/src/model/app.rs#L710) updates a shared engine. [macOS](../desktop/src/platform/macos/route.rs#L334) reuses the engine at the same sample rate. [Linux](../desktop/src/platform/linux/route.rs#L34) also passes the shared engine to the new route. Test both directions with and without callbacks during the switch.

## Major

### 6. Volume can change without a complete backup

**Partial.** In a temporary store, create a directory named `pending-volume.json` and start a test on a device with software volume control. The [session](../desktop/src/model/hearing.rs#L589) entered Running with no backup and no volume command. It silently treated a failed backup as manual volume control.

On macOS, [snapshot](../desktop/src/platform/macos/volume.rs#L115) skips unreadable channels. [Set maximum](../desktop/src/platform/macos/volume.rs#L131) enumerates the channels again. If channel 2 becomes readable between those calls, it can be raised without a saved value to [restore](../desktop/src/platform/macos/volume.rs#L158). This second path needs a device simulation.

**Expected.** Abort on storage errors. Raise only the exact channels whose original values were successfully persisted. Test transient read failures and a partially saved prior snapshot.

### 7. Maximum volume precedes teardown of the normal audio route

**Reproduced.** Start a simulated hearing test at 250 ms with a running route. The volume log recorded maximum immediately. At 449 ms the old route was still running. [Start](../desktop/src/model/app.rs#L520) changes volume before it requests the [delayed route update](../core/src/route/controller.rs#L205). Other audio could begin in that interval. No physical burst was measured.

**Expected.** Wait for confirmed teardown, recheck the selected device and playback activity, then raise volume. Assert that teardown precedes the first maximum-volume command even when the user cancels during startup.

### 8. Muting the output during a hearing test advances the threshold

**Reproduced.** Mute the simulated output immediately after Start and advance 12 seconds without responding. The test requested −60 and −40 dBFS tones and queued −20 dBFS. The [running checks](../desktop/src/model/hearing.rs#L341) omit the mute check used at startup.

**Expected.** Pause, restore volume and repeat the interrupted presentation after unmuting. Verify that mute during a tone or its response window never counts as a missed tone.

### 9. Start misses a newly active peer

**Reproduced.** Open the test introduction, write a fresh active Rust heartbeat from another process ID, then start within 250 ms. The test raised volume despite the live entry. [Start](../desktop/src/model/app.rs#L520) used the list cached by the [periodic heartbeat check](../desktop/src/model/app.rs#L695).

**Expected.** Refresh live peers immediately before Start, Resume and any volume increase. Verify that a stale record does not block the test. Finding 23 covers the separate Swift compatibility issue.

### 10. A mono device can pass the macOS hearing-test checks

**Code review.** A 48 kHz mono device can satisfy the [output](../desktop/src/platform/macos/hal.rs#L217) and [rate](../desktop/src/platform/macos/tone.rs#L317) checks. With one channel, [the writer](../desktop/src/platform/macos/tone.rs#L243) copies only the left signal. A right-ear trial could then record a missed tone that was never delivered.

**Expected.** Require two independently addressable output channels before raising volume and after a format change. Test mono, interleaved stereo and two single-channel buffers.

### 11. The test can count a tone the audio thread never rendered

**Code review.** [AudioCurve’s PipeWire backend](../desktop/src/platform/linux/tone.rs#L242) treats Paused as streaming. A full command queue only logs a failure. [macOS](../desktop/src/platform/macos/tone.rs#L403) checks a device flag. The [test timer](../desktop/src/model/hearing.rs#L329) starts when the tone is requested, so a stalled stream can advance the test in silence.

**Expected.** Verify callback progress before raising volume and confirm each tone reaches the renderer. Simulate a stream stuck in Paused, a dropped command and a mid-tone stall. Each should suspend or stop the test and restore volume.

### 12. A PipeWire outage can exhaust volume restoration retries

**Partial.** With the device still listed, five simulated restore failures removed the pending snapshot. That retry limit is intentional. During a real outage, [reconnection](../desktop/src/platform/linux/pw.rs#L419) retains the old graph while the [command handler](../desktop/src/platform/linux/pw.rs#L453) ignores volume writes. The [retry loop](../desktop/src/model/app.rs#L462) could exhaust the [limit](../core/src/volume.rs#L33) before the device becomes reachable.

**Expected.** Preserve the snapshot while the server is unavailable. Test a 15-second outage on a virtual output followed by reconnection. Verify that the original volume survives and is restored.

### 13. Failed PipeWire output creation can leave the system routed to silence

**Code review.** After AudioCurve takes the default sink, force [output creation](../desktop/src/platform/linux/sink.rs#L236) to fail twice. The code clears the release timer and leaves `out = None`. [Disconnect](../desktop/src/platform/linux/sink.rs#L281) schedules release only for a matching live stream. The virtual sink can remain the default with nowhere to send audio.

**Expected.** Schedule return of the previous default on every failed connection. Cancel it only after another connection succeeds. Verify the default and recovery journal after the final failure.

### 14. PipeWire can keep an output stream with no audio source

**Code review.** Stop the sink from draining its [64-entry queue](../desktop/src/platform/linux/sink.rs#L475) and request another connection after the queue fills. The [handoff error](../desktop/src/platform/linux/sink.rs#L247) drops the producer, but the consumer can still be connected. The [output callback](../desktop/src/platform/linux/sink.rs#L615) fills empty buffers with zeros. [Monitoring](../desktop/src/platform/linux/sink.rs#L425) can miss this state.

**Expected.** Fail the connection if the producer cannot be attached. Detect missing callbacks on active links while allowing ordinary silence. Test queue exhaustion and an unchanged graph with stalled callbacks.

### 15. A scheduled retry can rebuild a disabled route

**Reproduced.** Fail the first build at 200 ms, turn AudioCurve off at 650 ms, then tick at 701 ms. The model reported `enabled=false` and a running AirPods route. The [pending retry](../core/src/route/controller.rs#L140) remained valid until the [next route update](../core/src/route/controller.rs#L215) at 850 ms.

**Expected.** Invalidate pending builds when inputs change or recheck the target before building. Repeat with a different output ID and with a hearing test starting during the retry delay.

### 16. Auto level raises gain using a stopped route's last reading

**Reproduced.** Use the fake platform to render 24,000 frames of pink noise at −20 dB output gain. Turn processing off, wait for teardown and run Auto level without any further audio callbacks. Gain rose to 0 dB. The [timer](../desktop/src/model/auto_level.rs#L65) counted the same reading 60 times and [the model](../desktop/src/model/app.rs#L623) applied the result.

**Expected.** Require fresh meter data from the same route, profile and settings throughout the measurement. Leave gain unchanged when callbacks stop or the output changes.

### 17. AU scheduling ignores a −24 dB gain command

**Reproduced.** Render 60 blocks of 512 frames at 48 kHz using a 1 kHz sine with amplitude 0.02. After ten blocks, set output gain to −24 dB. Repeat from a fresh AU for each method.

| Method | Final measured gain | Parameter value |
| --- | ---: | ---: |
| No change | −0.0059 dB | 0 dB |
| Direct parameter write | −24.0059 dB | −24 dB |
| Immediate scheduled event | −0.0059 dB | 0 dB |
| Scheduled event at frame 5,248 | −0.0059 dB | 0 dB |

**Expected.** Scheduled writes should reach the same final gain as direct writes at the requested time. The [render block](../AU/AudioCurveAudioUnit.swift#L587) discards the event list. Test multiple offsets and ramps in one block as well as the final level.

### 18. AU state exposes unrelated saved profile names

**Reproduced.** Save two profiles, activate one and decode `PluginChannel.status` from the AU's ordinary [full state](../AU/AudioCurveAudioUnit.swift#L465). The other profile's name and UUID were present. The [status payload](../AU/AudioCurveAudioUnit.swift#L262) also includes output selections, assignments and detected hosts. An external host could retain these in a project. No exported project was inspected.

**Expected.** Keep unrelated local metadata out of restorable effect state. Verify that a saved session restores its audio settings without including other profile names or device IDs.

### 19. Safe Rust calls can violate the triple buffer's ownership rules

**Code review.** The public [triple buffer](../dsp/src/triple.rs#L25) implements `Sync` and allows reads and writes through shared references. Two writers can both load the same back index and write to the same `UnsafeCell`. The [kernel handle](../dsp/src/kernel.rs#L546) exposes the writer as a safe method. The desktop and AU wrappers serialize writes. No race was observed in either application.

**Expected.** Enforce one reader and one writer through ownership or serialize control-side writers internally. Keep the render thread lock-free. Verify the ownership contract with compile-time checks or a concurrency model.

### 20. A failed output assignment looks saved

**Reproduced.** In a temporary store, create a directory named `assignments.json` and assign a saved profile to an output. The assignment appeared in memory and disappeared on reload. The [store](../core/src/store/mod.rs#L224) discards the write error and [the model](../desktop/src/model/app.rs#L819) accepts the in-memory result.

**Expected.** Report the failed assignment separately from a successful profile save. Allow retry without creating another profile. Verify the assignment and level settings after reopening.

### 21. Starting in bypass changes the first impulse at larger block sizes

**Reproduced.** Enable bypass before processing starts. At 48 kHz and a −20 dBFS ceiling, place a 0.85 impulse at frame 10. At frame 410 the output was 0.85 with 64- or 128-frame blocks and 0.097724 with 256, 512 or 4,096. The [kernel](../dsp/src/kernel.rs#L277) chooses protection for the first block before initializing the bypass state.

**Expected.** Preserve the delayed input from the first frame when already bypassed. Test cold starts and reset separately from the active fade in finding 1.

### 22. Safety reports attenuation that the listener does not receive

**Reproduced.** Run a 1 kHz sine at amplitude 0.85 for three seconds in bypass with a −20 dBFS ceiling. Output remained at 0.85 while Safety reported 19.58 dB of reduction in each channel. [Meter aggregation](../dsp/src/kernel.rs#L499) includes the discarded processed signal.

**Expected.** Show actual output attenuation or mark protection inactive once the transition ends. Verify both ears with a sustained signal.

### 23. The README promises app and AU coordination that is unavailable

**Reproduced.** Swift saved at least three profiles, a working copy and an active heartbeat. Given the same temporary directory, Rust found zero profiles, no working copy and no heartbeat. The [migration design](superpowers/specs/2026-11-18-egui-app-design.md#L53) explicitly accepts separate stores. The README still promises [hearing-test blocking](../README.md#L60), [shared profiles and duplicate-processing warnings](../README.md#L101).

**Expected.** Document the current limits in the README and test introduction. Avoid presenting a plug-in assignment as controlling the desktop app. Require cross-format tests before advertising automatic coordination.

### 24. The desktop guide describes a real macOS launch as a silent demo

**Code review.** The [desktop README](../desktop/README.md#L8) recommends `cargo run` under a description of a simulated platform. On macOS, [startup](../desktop/src/main.rs#L58) selects the real backend and standard profile store and runs migration.

**Expected.** Identify the real devices and storage used by that command. Point developers to the fake platform tests for isolated work.

### 25. Gain charts show the wrong curve when compression is off

**Code review.** Use 60 dB HL at 1 kHz, Speech mode, 100% strength and zero tone and trim. The [desktop chart](../desktop/src/ui/gain.rs#L27) and [AU chart](../AU/PluginViewModel.swift#L368) calculate 36 dB for soft sounds. With compression off, [the DSP settings](../core/src/fitting.rs#L210) apply 15 dB at all levels.

**Expected.** Derive the chart from the effective fitting. Compare soft, medium and loud markers with the DSP parameters for both compression states.

### 26. A saved Off setting can be impossible to reverse without a tray

**Code review.** Turn AudioCurve off via the [tray menu](../desktop/src/model/menu.rs#L68), then reopen on a desktop where the tray is unavailable. The [main window](../desktop/src/ui/main_window.rs#L33) changes bypass only. [Processing](../desktop/src/model/app.rs#L639) also requires the persisted enabled setting. The Linux installation guide specifies a tray, so this concerns loss of tray access after setup.

**Expected.** Offer an Enable action in the main window while Off. Test the saved disabled state with `set_tray_available(false)` and confirm that re-enabling survives restart.

## Minor

### 27. The hearing-test results can push Save and Discard below the window

**Reproduced.** At 720 × 750 with manual volume and all warning categories present, the Save button occupied y = 746–771. Only four points were visible. The [results view](../desktop/src/ui/hearing_test.rs#L417) has a fixed-height chart and no scrolling.

**Expected.** Keep the action row visible or reachable by scrolling. Verify Save, Discard and Retry at minimum size with long translations.

### 28. Turning the engine off and back on can leave it failed

**Reproduced.** Trigger two render failures within the failure window. Turn the engine off, wait 201 ms, then turn it on again. The model remained in `Failed(Plugin)` without rebuilding. [Turning on](../desktop/src/model/app.rs#L299) checks the visible state, which has already become Off, while the [failure flag](../core/src/route/controller.rs#L217) persists.

**Expected.** An explicit On should retry regardless of toggle speed. Keep automatic retries suppressed after repeated failures. The existing Try Again button is a workaround.

### 29. Duplicate fails for a valid 60-character profile name

**Reproduced in Rust and Swift.** Save a profile named with 60 copies of the letter `a` and choose Duplicate. Rust returned `NameTaken` and Swift also rejected the copy. Both [Rust](../core/src/store/mod.rs#L177) and [Swift](../Packages/AudioCurveCore/Sources/AudioCurveCore/ProfileStore.swift#L115) check uniqueness before truncation removes the suffix.

**Expected.** Reserve space for the localized suffix and copy number before checking the final name. Verify two successive duplicates.

### 30. Level meters retain the previous signal after reset

**Reproduced.** Render 5,000 samples at 0.4, call [reset](../dsp/src/kernel.rs#L409), then render 512 zeros. The input meter still showed −10.43 dB RMS and −8.81 dB peak. This observation concerns meter history only.

**Expected.** After reset, the same silent block should give the same reading as a fresh kernel.

### 31. Active status stays green during bypass

**Code review.** Enable bypass while a route is running. The [status line](../desktop/src/model/status.rs#L22) and [tray icon](../desktop/src/model/menu.rs#L55) use route state alone, so both can indicate Active when profile processing is bypassed.

**Expected.** Display Bypass and a neutral icon when the route is running with processing bypassed.

### 32. Hearing-test records carry the wrong app version

**Code review.** The [measurement record](../desktop/src/model/hearing.rs#L502) takes `CARGO_PKG_VERSION` from the [desktop crate](../desktop/Cargo.toml#L3), currently 0.1.0. The [app version](../project.yml#L19) is 2.2.0 in this checkout and can be overridden by [release packaging](../.github/workflows/release.yml#L58).

**Expected.** A saved record should identify the release that created it. Compare the recorded version against the packaged app in a release test.

### 33. A version-only rebuild can keep the previous bundle version

**Reproduced by dry run.** With an up-to-date arm64 bundle and [build stamp](../Makefile#L158), run `make -n release ARCHS=arm64 MARKETING_VERSION=123.456.789`. The output listed signing, verification and the final message. It omitted the plist update. No signing was performed.

**Expected.** A change in the effective version or architecture list should invalidate the bundle. Verify the plist and binaries after two consecutive builds with different settings.

### 34. Deleting an assigned profile leaves the output menu with no checked choice

**Code review.** Assign a profile to an output, [delete the profile](../desktop/src/model/editor.rs#L198) and open the [output submenu](../desktop/src/model/menu.rs#L137). The stale ID matches neither a remaining profile nor the unassigned option. [Pruning](../desktop/src/model/app.rs#L819) occurs on a later assignment write.

**Expected.** Remove invalid profile references on deletion and load. Preserve independent output levels. Verify that exactly one menu item is checked immediately and after reopening.

## Reproducing the offline checks

The separate evidence archive for this report contains `run.py`, `probes.rs`, `main.swift` and `observations.txt`. Extract the files together. From the repository root on macOS, with Python 3 and the project toolchain installed, run

```sh
python3 /path/to/extracted/run.py
```

The runner compiles against the checked-out sources and redirects AU storage to a temporary directory. On the reviewed revision it exits with status 1 because the regression assertions fail. Compare the output with `observations.txt`. These checks are independent of `make test`.

| Finding | Offline check |
| --- | --- |
| 1 | `all_rates` and `closed_fade` |
| 2 | `ui_after_output_change` |
| 3 | AU working-copy restoration and Save in `main.swift` |
| 4 | `profile_switch_drag` |
| 5 | `route_tail` |

## Verification before release

- [ ] **DSP and device changes (1, 5, 15, 16, 21, 22, 30).** Run the boundary impulses against debug and release builds. Check that the first silent block on a new output stays silent and that only fresh data affects gain.
- [ ] **Hearing test (2, 6–12, 27, 32).** Record the order of device selection, teardown, backup, volume changes and restoration. Exercise mute, cancellation, unavailable storage, missing callbacks and reconnects on simulated devices.
- [ ] **Profiles and AU (3, 4, 17, 18, 20, 23, 29, 34).** Compare stored profiles before and after each operation. Inspect serialized state and verify scheduled changes by offline rendering in an external host.
- [ ] **Platform and packaging (13, 14, 19, 24–26, 28, 31, 33).** Verify recovery with virtual PipeWire devices, check the Rust ownership contract and repeat the UI and packaging cases.
- [ ] **Full suite.** Add regression cases to their corresponding suites and run `make test`. Record which platform and hardware checks actually ran.
