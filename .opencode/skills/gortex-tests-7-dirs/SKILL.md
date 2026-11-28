---
name: gortex-tests-7-dirs
description: "Work in the tests +7 dirs area — 183 symbols across 12 files (83% cohesion)"
---

# tests +7 dirs

183 symbols | 12 files | 83% cohesion

## When to Use

Use this skill when working on files in:
- `core/src/store/mod.rs`
- `core/tests/volume_snapshot.rs`
- `desktop/src/model/app.rs`
- `desktop/src/model/hearing.rs`
- `desktop/src/platform/fake.rs`
- `desktop/src/platform/macos/hal.rs`
- `desktop/src/screenshots.rs`
- `desktop/src/ui/hearing_test.rs`
- `desktop/tests/auto_level_restore.rs`
- `desktop/tests/hearing_session.rs`
- `desktop/tests/macos_hal.rs`
- `desktop/tests/ui_hearing_settings.rs`

## Key Files

| File | Symbols |
|------|---------|
| `core/src/store/mod.rs` | clear_pending_volume, pending_volumes, uid |
| `core/tests/volume_snapshot.rs` | pending_volume_is_saved_read_and_cleared |
| `desktop/src/model/app.rs` | with_hearing, close_hearing_test, open_hearing_test_with, date, hearing_blocking_host_name, ... |
| `desktop/src/model/hearing.rs` | shut_down, output, remind_volume_down, stop_reason, set_test_date, ... |
| `desktop/src/platform/fake.rs` | set_outputs, FakeControl, volume_log, f, event_log, ... |
| `desktop/src/platform/macos/hal.rs` | Listener, selector, is_registered, registered, ListenerBlock, ... |
| `desktop/src/screenshots.rs` | hearing_test_running, test_date, the_hearing_test_result_carries_the_fixed_date, open_hearing_test, hearing_test_result |
| `desktop/src/ui/hearing_test.rs` | m, p, now, running, ui |
| `desktop/tests/auto_level_restore.rs` | pending_volume_of_absent_device_waits_until_it_returns |
| `desktop/tests/hearing_session.rs` | c, window_closed_stops_the_test, low_sample_rate_refuses_start_and_stops_a_running_test, l, a_pending_snapshot_is_adopted_not_replaced_when_raising_again, ... |
| `desktop/tests/macos_hal.rs` | listen_registers_on_the_system_object_and_removes_on_drop |
| `desktop/tests/ui_hearing_settings.rs` | done_screen_saves_with_default_name, m, m, m, m, ... |

## Entry Points

- `desktop/tests/hearing_session.rs::start_is_refused_when_muted_or_others_playing_or_other_host`
- `desktop/tests/hearing_session.rs::others_playing_pauses_and_resume_rechecks`
- `desktop/tests/ui_hearing_settings.rs::each_hearing_phase_renders`
- `desktop/tests/hearing_session.rs::manual_volume_output_runs_without_raising_and_cancel_returns_to_intro`
- `desktop/tests/hearing_session.rs::full_run_saves_a_profile_assigned_to_the_output`

## Connected Communities

- **tests +8 dirs** (46 cross-edges)
- **store +3 dirs · flat** (14 cross-edges)
- **core/src +13 dirs** (12 cross-edges)
- **tests +3 dirs** (5 cross-edges)
- **hearing_test +5 dirs** (5 cross-edges)
- **core/src +1 dirs · assignment** (4 cross-edges)
- **tests +6 dirs** (4 cross-edges)
- **tests +2 dirs · Lang** (3 cross-edges)
- **ui · secondary** (3 cross-edges)
- **tests +2 dirs · validate** (3 cross-edges)
- **store +1 dirs** (3 cross-edges)
- **model +1 dirs · run_measurement** (2 cross-edges)
- **model +3 dirs · MenuItem** (2 cross-edges)
- **tests · snapshot_set_max_and_restore_ro…** (1 cross-edges)
- **core/src +1 dirs · meters** (1 cross-edges)
- **tests +1 dirs · split** (1 cross-edges)
- **platform/macos +1 dirs · ObjectId** (1 cross-edges)
- **desktop/src +1 dirs · Shot** (1 cross-edges)
- **route** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-101")
explore(operation:"context", task:"understand tests +7 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"desktop/tests/hearing_session.rs::start_is_refused_when_muted_or_others_playing_or_other_host"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
