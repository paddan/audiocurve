---
name: gortex-dsp-src-3-dirs
description: "Work in the dsp/src +3 dirs area — 82 symbols across 7 files (83% cohesion)"
---

# dsp/src +3 dirs

82 symbols | 7 files | 83% cohesion

## When to Use

Use this skill when working on files in:
- `core/tests/fitting_rule.rs`
- `dsp/src/compressor.rs`
- `dsp/src/kernel.rs`
- `dsp/src/params.rs`
- `dsp/tests/compressor.rs`
- `dsp/tests/layout.rs`
- `dsp/tests/support/mod.rs`

## Key Files

| File | Symbols |
|------|---------|
| `core/tests/fitting_rule.rs` | gain_curve_matches_rust |
| `dsp/src/compressor.rs` | level_out, fast_db, t, timing, weight, ... |
| `dsp/src/kernel.rs` | run, timing, p, speech, water_level, ... |
| `dsp/src/params.rs` | gain_db, b, BandFitting, gain_loud_db, compression_ratio, ... |
| `dsp/tests/compressor.rs` | steady_state_gain, fitting, release_ms, band_ceiling_infinite_is_noop, band_ceiling_caps_output, ... |
| `dsp/tests/layout.rs` | gain_curve |
| `dsp/tests/support/mod.rs` | hl, pts, f, pump_fit, s, ... |

## Connected Communities

- **tests +1 dirs · split** (1 cross-edges)
- **dsp/src · soft_knee_db** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-123")
explore(operation:"context", task:"understand dsp/src +3 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
