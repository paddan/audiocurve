---
name: gortex-dsp-src-1-dirs-process
description: "Work in the dsp/src +1 dirs · process area — 79 symbols across 2 files (93% cohesion)"
---

# dsp/src +1 dirs · process

79 symbols | 2 files | 93% cohesion

## When to Use

Use this skill when working on files in:
- `dsp/src/limiter.rs`
- `dsp/tests/limiter.rs`

## Key Files

| File | Symbols |
|------|---------|
| `dsp/src/limiter.rs` | h_sum, latency_frames, latency, new, Chan, ... |
| `dsp/tests/limiter.rs` | block, r, ceiling, tp_signals, true_peak_stays_below_ceiling, ... |

## Connected Communities

- **support/measure · two_tone** (1 cross-edges)
- **dsp/src · soft_knee_db** (1 cross-edges)
- **tests · max_abs** (1 cross-edges)
- **platform/macos · cycle** (1 cross-edges)
- **support/measure · db_to_lin** (1 cross-edges)
- **tests/support · noise** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-126")
explore(operation:"context", task:"understand dsp/src +1 dirs · process", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
