---
name: gortex-hearing-test-5-dirs
description: "Work in the hearing_test +5 dirs area — 116 symbols across 8 files (83% cohesion)"
---

# hearing_test +5 dirs

116 symbols | 8 files | 83% cohesion

## When to Use

Use this skill when working on files in:
- `core/src/fitting.rs`
- `core/src/hearing_test/calibration.rs`
- `core/src/hearing_test/staircase.rs`
- `core/tests/hearing_test.rs`
- `core/tests/test_calibration.rs`
- `desktop/src/model/hearing.rs`
- `desktop/src/screenshots.rs`
- `desktop/tests/hearing_session.rs`

## Key Files

| File | Symbols |
|------|---------|
| `core/src/fitting.rs` | Hash |
| `core/src/hearing_test/calibration.rs` | retspl, Transducer, hl, frequency_hz, f, ... |
| `core/src/hearing_test/staircase.rs` | EARS, level, position, result, presentations, ... |
| `core/tests/hearing_test.rs` | never_exceeds_cap, asymmetry_flagged, extra_responses_ignored, floor_is_minus10, calibration, ... |
| `core/tests/test_calibration.rs` | default_transducer_from_name, conversion_round_trips, retspl_shape, max_hl_is_multiple_of5_and_under_cap, rounding_and_clamp, ... |
| `desktop/src/model/hearing.rs` | t, transducer, set_transducer_choice |
| `desktop/src/screenshots.rs` | entry, hears |
| `desktop/tests/hearing_session.rs` | entry, played_hl, m |

## Connected Communities

- **model +3 dirs · MenuItem** (5 cross-edges)
- **tests +7 dirs** (2 cross-edges)
- **tests +1 dirs · split** (2 cross-edges)
- **tests +2 dirs · validate** (1 cross-edges)
- **hearing_test** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-38")
explore(operation:"context", task:"understand hearing_test +5 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
