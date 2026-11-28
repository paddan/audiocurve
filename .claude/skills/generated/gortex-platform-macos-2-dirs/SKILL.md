---
name: gortex-platform-macos-2-dirs
description: "Work in the platform/macos +2 dirs area — 109 symbols across 10 files (81% cohesion)"
---

# platform/macos +2 dirs

109 symbols | 10 files | 81% cohesion

## When to Use

Use this skill when working on files in:
- `desktop/src/platform/fake.rs`
- `desktop/src/platform/macos/audio.rs`
- `desktop/src/platform/macos/capture_check.rs`
- `desktop/src/platform/macos/diag.rs`
- `desktop/src/platform/macos/route.rs`
- `desktop/src/platform/macos/system.rs`
- `desktop/src/platform/mod.rs`
- `desktop/tests/macos_hal.rs`
- `desktop/tests/macos_route.rs`
- `desktop/tests/ui_plots.rs`

## Key Files

| File | Symbols |
|------|---------|
| `desktop/src/platform/fake.rs` | poll_events |
| `desktop/src/platform/macos/audio.rs` | MacAudio, check_capture, events, waker, running, ... |
| `desktop/src/platform/macos/capture_check.rs` | since_last_callback, callbacks, since_start, since_signal, stalled_mid_run, ... |
| `desktop/src/platform/macos/diag.rs` | log, path, msg |
| `desktop/src/platform/macos/route.rs` | started, device_uid, engine, a_failed_start_reports_once_and_has_no_start_time, mute, ... |
| `desktop/src/platform/macos/system.rs` | app_name, bundle_id |
| `desktop/src/platform/mod.rs` | route_id, poll_events, PlatformEvent, CaptureLooksDenied, OutputsChanged, ... |
| `desktop/tests/macos_hal.rs` | event_queue_drains_in_order_and_wakes_on_each_push |
| `desktop/tests/macos_route.rs` | device_events_push_sample_rate_changed, a_route_whose_callbacks_stopped_for_5s_is_reported_stalled_once, the_grace_period_after_a_wake_suppresses_a_stall, audio, engine, ... |
| `desktop/tests/ui_plots.rs` | S, m, ears |

## Entry Points

- `desktop/tests/macos_route.rs::the_grace_period_after_a_wake_suppresses_a_stall`
- `desktop/src/platform/macos/route.rs::a_pending_start_has_no_start_time_and_never_stalls`

## Connected Communities

- **platform/macos · new** (5 cross-edges)
- **model +3 dirs · MenuItem** (3 cross-edges)
- **platform/macos +1 dirs · create_aggregate** (2 cross-edges)
- **tests +2 dirs · route_then_wait** (2 cross-edges)
- **platform/macos +1 dirs · stalls_escalate_within_the_wind…** (2 cross-edges)
- **platform/macos · run_frames** (2 cross-edges)
- **platform/macos · get** (1 cross-edges)
- **platform/macos +1 dirs · MacRoute** (1 cross-edges)
- **tests +8 dirs** (1 cross-edges)
- **platform/macos · cycle** (1 cross-edges)
- **dsp/src +6 dirs** (1 cross-edges)
- **platform/macos +1 dirs · ObjectId** (1 cross-edges)
- **dsp/src +1 dirs · read** (1 cross-edges)
- **platform +3 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-106")
explore(operation:"context", task:"understand platform/macos +2 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"desktop/tests/macos_route.rs::the_grace_period_after_a_wake_suppresses_a_stall"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
