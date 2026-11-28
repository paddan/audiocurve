---
name: gortex-core-src-13-dirs
description: "Work in the core/src +13 dirs area — 304 symbols across 30 files (69% cohesion)"
---

# core/src +13 dirs

304 symbols | 30 files | 69% cohesion

## When to Use

Use this skill when working on files in:
- `core/src/auto_level.rs`
- `core/src/fitting.rs`
- `core/src/hearing_test/calibration.rs`
- `core/src/hearing_test/record.rs`
- `core/src/hearing_test/staircase.rs`
- `core/src/outputs.rs`
- `core/src/profile.rs`
- `core/src/route/controller.rs`
- `core/src/route/decision.rs`
- `core/src/store/files.rs`
- `core/tests/fitting_rule.rs`
- `core/tests/hearing_test.rs`
- `core/tests/support/mod.rs`
- `core/tests/test_warning.rs`
- `desktop/src/lifecycle.rs`
- `desktop/src/model/app.rs`
- `desktop/src/model/editing_input.rs`
- `desktop/src/model/hearing.rs`
- `desktop/src/model/status.rs`
- `desktop/src/platform/macos/capture_check.rs`
- `desktop/src/platform/macos/hal.rs`
- `desktop/src/platform/macos/route.rs`
- `desktop/src/ui/hearing_test.rs`
- `desktop/src/ui/profile_menu.rs`
- `desktop/tests/lifecycle.rs`
- `desktop/tests/support/mod.rs`
- `desktop/tests/ui_plots.rs`
- `dsp/src/params.rs`
- `dsp/tests/support/measure/mod.rs`
- `dsp/tests/support/measure/prescription.rs`

## Key Files

| File | Symbols |
|------|---------|
| `core/src/auto_level.rs` | Clone, Debug, PartialEq, Copy |
| `core/src/fitting.rs` | Eq |
| `core/src/hearing_test/calibration.rs` | CalibrationKind, Deserialize, Serialize, Nominal |
| `core/src/hearing_test/record.rs` | HearingTestRecord, output, device_name, flags, date, ... |
| `core/src/hearing_test/staircase.rs` | flags, ear, frequency_hz, TestPoint, hl, ... |
| `core/src/outputs.rs` | tone, device, input_gain_db, strength, OutputAssignment, ... |
| `core/src/profile.rs` | frequency_hz, STANDARD_FREQUENCIES, fmt, frequency_hz, WrongTrimCount, ... |
| `core/src/route/controller.rs` | 0, RouteBuildError, builder, new |
| `core/src/route/decision.rs` | device_uid, inputs, Denied, device_uid, Unknown, ... |
| `core/src/store/files.rs` | value, T, version, EnvelopeRef |
| `core/tests/fitting_rule.rs` | flat_audiogram, hl |
| `core/tests/hearing_test.rs` | not_converged_bails_out |
| `core/tests/support/mod.rs` | hl, freqs, example_profile, points, points, ... |
| `core/tests/test_warning.rs` | default_result_name_is_device_and_date |
| `desktop/src/lifecycle.rs` | Hide, CloseAction, Quit |
| `desktop/src/model/app.rs` | UiRequest, OpenSettings, OpenWindow |
| `desktop/src/model/editing_input.rs` | moved, target, start, DragState |
| `desktop/src/model/hearing.rs` | now, Gap, id, env, device, ... |
| `desktop/src/model/status.rs` | Positive, Tone, status_text, Neutral, m, ... |
| `desktop/src/platform/macos/capture_check.rs` | Failed, StallReport, Rebuild |
| `desktop/src/platform/macos/hal.rs` | fmt, HalError, status, f, call |
| `desktop/src/platform/macos/route.rs` | build_error, e |
| `desktop/src/ui/hearing_test.rs` | ui, show, assign, name, m, ... |
| `desktop/src/ui/profile_menu.rs` | SaveAs, 0, Rename, PromptKind |
| `desktop/tests/lifecycle.rs` | tray_icon_follows_the_route_as_menu_bar_icon_does |
| `desktop/tests/support/mod.rs` | example_profile, audiogram_from, points |
| `desktop/tests/ui_plots.rs` | Speech, Music, Mode, Auto |
| `dsp/src/params.rs` | in_rms_db, reduction_db, in_peak_db, out_peak_db, Meters, ... |
| `dsp/tests/support/measure/mod.rs` | Left, Right, Ear |
| `dsp/tests/support/measure/prescription.rs` | rule, Music, Speech, hl_at, strength, ... |

## Connected Communities

- **model +1 dirs · intro** (5 cross-edges)
- **tests +7 dirs** (4 cross-edges)
- **hearing_test +5 dirs** (4 cross-edges)
- **tests +6 dirs** (3 cross-edges)
- **store +3 dirs · flat** (1 cross-edges)
- **tests +8 dirs** (1 cross-edges)
- **ui · secondary** (1 cross-edges)
- **tests +2 dirs · Lang** (1 cross-edges)
- **UI +3 dirs** (1 cross-edges)
- **tests +5 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-58")
explore(operation:"context", task:"understand core/src +13 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
