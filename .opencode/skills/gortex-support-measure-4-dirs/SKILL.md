---
name: gortex-support-measure-4-dirs
description: "Work in the support/measure +4 dirs area — 103 symbols across 8 files (81% cohesion)"
---

# support/measure +4 dirs

103 symbols | 8 files | 81% cohesion

## When to Use

Use this skill when working on files in:
- `desktop/src/main.rs`
- `desktop/tests/ui_plots.rs`
- `dsp/examples/measure.rs`
- `dsp/tests/support/measure/metrics.rs`
- `dsp/tests/support/measure/mod.rs`
- `dsp/tests/support/measure/prescription.rs`
- `dsp/tests/support/measure/signals.rs`
- `dsp/tests/support/mod.rs`

## Key Files

| File | Symbols |
|------|---------|
| `desktop/src/main.rs` | after_teardown, waker, quit_on_signals |
| `desktop/tests/ui_plots.rs` | segmented_control_selects_on_click |
| `dsp/examples/measure.rs` | main |
| `dsp/tests/support/measure/metrics.rs` | thdn, left, a, a, output, ... |
| `dsp/tests/support/measure/mod.rs` | mode, run_all, write_wav, Speech, Music, ... |
| `dsp/tests/support/measure/prescription.rs` | tone, mode, a, fittings, ear, ... |
| `dsp/tests/support/measure/signals.rs` | phase, fs, seconds, sine, level_dbfs, ... |
| `dsp/tests/support/mod.rs` | fs, thd_n_db, f, x |

## Connected Communities

- **tests +1 dirs · split** (4 cross-edges)
- **dsp/src +3 dirs** (4 cross-edges)
- **tests/support · noise** (3 cross-edges)
- **support/measure · two_tone** (3 cross-edges)
- **dsp/src · process** (2 cross-edges)
- **dsp/src +2 dirs** (2 cross-edges)
- **support/measure · ltass** (2 cross-edges)
- **support/measure · db_to_lin** (2 cross-edges)
- **dsp/src +6 dirs** (2 cross-edges)
- **tests +3 dirs** (2 cross-edges)
- **ui · secondary** (1 cross-edges)
- **support/measure · fft** (1 cross-edges)
- **support/measure · write** (1 cross-edges)
- **core/src +13 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-129")
explore(operation:"context", task:"understand support/measure +4 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
