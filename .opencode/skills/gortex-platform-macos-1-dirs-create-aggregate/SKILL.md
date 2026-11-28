---
name: gortex-platform-macos-1-dirs-create-aggregate
description: "Work in the platform/macos +1 dirs · create_aggregate area — 117 symbols across 5 files (87% cohesion)"
---

# platform/macos +1 dirs · create_aggregate

117 symbols | 5 files | 87% cohesion

## When to Use

Use this skill when working on files in:
- `desktop/src/platform/macos/hal.rs`
- `desktop/src/platform/macos/route.rs`
- `desktop/src/platform/macos/tone.rs`
- `desktop/tests/lifecycle.rs`
- `desktop/tests/macos_tone.rs`

## Key Files

| File | Symbols |
|------|---------|
| `desktop/src/platform/macos/hal.rs` | selector, T, call, object, value, ... |
| `desktop/src/platform/macos/route.rs` | s, tap_uid, list, any, string, ... |
| `desktop/src/platform/macos/tone.rs` | render, drop, new, offset, the_slot_hands_over_each_command_once, ... |
| `desktop/tests/lifecycle.rs` | a_panic_tears_the_route_down_before_aborting, a_second_signal_tears_the_route_down_while_the_main_thread_hangs, hw_with_output, sigterm_child_leaves_no_route |
| `desktop/tests/macos_tone.rs` | start_fails_for_an_unknown_device, start_play_silent_and_stop_on_default_output, enabled, Guard, 0 |

## Entry Points

- `desktop/tests/lifecycle.rs::sigterm_child_leaves_no_route`
- `desktop/tests/macos_tone.rs::start_play_silent_and_stop_on_default_output`
- `desktop/tests/lifecycle.rs::a_second_signal_tears_the_route_down_while_the_main_thread_hangs`

## Connected Communities

- **platform/macos · get** (4 cross-edges)
- **platform/macos · cycle** (3 cross-edges)
- **core/src +1 dirs · ToneSynth** (3 cross-edges)
- **platform/macos +1 dirs · ObjectId** (2 cross-edges)
- **tests +2 dirs · route_then_wait** (2 cross-edges)
- **platform/macos +3 dirs** (2 cross-edges)
- **platform +3 dirs** (2 cross-edges)
- **hearing_test +5 dirs** (1 cross-edges)
- **dsp/src +6 dirs** (1 cross-edges)
- **tests +8 dirs** (1 cross-edges)
- **tests +7 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-73")
explore(operation:"context", task:"understand platform/macos +1 dirs · create_aggregate", format:"gcx")
relations(operation:"usages", target:{symbol:"desktop/tests/lifecycle.rs::sigterm_child_leaves_no_route"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
