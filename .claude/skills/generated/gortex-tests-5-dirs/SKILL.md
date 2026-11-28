---
name: gortex-tests-5-dirs
description: "Work in the tests +5 dirs area — 104 symbols across 13 files (67% cohesion)"
---

# tests +5 dirs

104 symbols | 13 files | 67% cohesion

## When to Use

Use this skill when working on files in:
- `core/src/editing.rs`
- `core/src/fitting.rs`
- `core/src/profile.rs`
- `core/tests/audiogram_editing.rs`
- `core/tests/fitting_rule.rs`
- `core/tests/hearing_profile.rs`
- `core/tests/hearing_test.rs`
- `desktop/src/model/editing_input.rs`
- `desktop/src/model/editor.rs`
- `desktop/src/ui/audiogram.rs`
- `desktop/src/ui/hearing_test.rs`
- `dsp/src/spectrum.rs`
- `dsp/tests/prescription.rs`

## Key Files

| File | Symbols |
|------|---------|
| `core/src/editing.rs` | band, reset_trim, nudge_trim, p, p, ... |
| `core/src/fitting.rs` | bands, strength, interpolated_hl, hi, a, ... |
| `core/src/profile.rs` | other, PartialOrd, t, Ord, ear, ... |
| `core/tests/audiogram_editing.rs` | trim_clamp_and_reset |
| `core/tests/fitting_rule.rs` | params_packing, prescription_cases_match_fixture, short_trim_array_does_not_crash, ear, tone_keeps_soft_treble_and_lowers_loud_by6, ... |
| `core/tests/hearing_profile.rs` | audiogram_accessors |
| `core/tests/hearing_test.rs` | retest_mismatch_flagged |
| `desktop/src/model/editing_input.rs` | ear_name, key, now, gain_key_ear, e, ... |
| `desktop/src/model/editor.rs` | Right, single, Left, Both, GainEars, ... |
| `desktop/src/ui/audiogram.rs` | color, p, ear, c, draw_marker |
| `desktop/src/ui/hearing_test.rs` | w, warning_text |
| `dsp/src/spectrum.rs` | position |
| `dsp/tests/prescription.rs` | prescription_cases_match_fixture |

## Connected Communities

- **tests +2 dirs · validate** (4 cross-edges)
- **core/src +2 dirs · sel** (2 cross-edges)
- **store +3 dirs · Editor** (2 cross-edges)
- **ui +3 dirs** (2 cross-edges)
- **core/src +13 dirs** (1 cross-edges)
- **dsp/src +1 dirs · read** (1 cross-edges)
- **hearing_test +5 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-89")
explore(operation:"context", task:"understand tests +5 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
