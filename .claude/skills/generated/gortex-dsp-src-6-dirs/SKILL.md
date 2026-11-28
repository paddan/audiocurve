---
name: gortex-dsp-src-6-dirs
description: "Work in the dsp/src +6 dirs area — 148 symbols across 14 files (89% cohesion)"
---

# dsp/src +6 dirs

148 symbols | 14 files | 89% cohesion

## When to Use

Use this skill when working on files in:
- `desktop/src/engine.rs`
- `desktop/src/model/app.rs`
- `desktop/src/platform/macos/hal.rs`
- `desktop/tests/fake_platform.rs`
- `desktop/tests/macos_route.rs`
- `dsp/examples/render.rs`
- `dsp/src/kernel.rs`
- `dsp/src/lib.rs`
- `dsp/src/params.rs`
- `dsp/src/spectrum.rs`
- `dsp/tests/bench.rs`
- `dsp/tests/ffi.rs`
- `dsp/tests/kernel.rs`
- `dsp/tests/spectrum.rs`

## Key Files

| File | Symbols |
|------|---------|
| `desktop/src/engine.rs` | spectrum, p, sample_rate, new, last_params, ... |
| `desktop/src/model/app.rs` | now, reload_engine |
| `desktop/src/platform/macos/hal.rs` | nominal_sample_rate, id |
| `desktop/tests/fake_platform.rs` | pumping_a_running_route_moves_the_meters, shared |
| `desktop/tests/macos_route.rs` | engine, engine_with_sample_rate_keeps_params, engine_follows_the_aggregate_rate, rate |
| `dsp/examples/render.rs` | p, write_wav, r, read_wav, main, ... |
| `dsp/src/kernel.rs` | p, r, fs, max_frames, reset, ... |
| `dsp/src/lib.rs` | ac_kernel_free, ac_kernel_new, Kernel, k, k, ... |
| `dsp/src/params.rs` | auto_mode, active, output_gain_db, music_left, limiter_enabled, ... |
| `dsp/src/spectrum.rs` | fs, new |
| `dsp/tests/bench.rs` | under_budget |
| `dsp/tests/ffi.rs` | ffi_roundtrip |
| `dsp/tests/kernel.rs` | l, unity_is_transparent, hf_bursts_do_not_pump_bass, r, p, ... |
| `dsp/tests/spectrum.rs` | l, frequencies_log_spaced, hz, r, right_channel_is_separate, ... |

## Entry Points

- `dsp/examples/render.rs::main`
- `dsp/tests/kernel.rs::activity_switch_is_a_smooth_crossfade`
- `desktop/tests/macos_route.rs::engine_follows_the_aggregate_rate`
- `dsp/tests/kernel.rs::low_fs_strong_profile_is_finite_and_below_ceiling`

## Connected Communities

- **dsp/src +1 dirs · read** (4 cross-edges)
- **tests +2 dirs · route_then_wait** (2 cross-edges)
- **platform/macos +2 dirs** (2 cross-edges)
- **tests +8 dirs** (2 cross-edges)
- **dsp/src · Ear** (2 cross-edges)
- **dsp/src · put** (1 cross-edges)
- **platform/macos · get** (1 cross-edges)
- **dsp/src · process** (1 cross-edges)
- **dsp/src +1 dirs · store4** (1 cross-edges)
- **dsp/src +3 dirs** (1 cross-edges)
- **platform +3 dirs** (1 cross-edges)
- **tests +7 dirs** (1 cross-edges)
- **platform/macos · cycle** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-51")
explore(operation:"context", task:"understand dsp/src +6 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"dsp/examples/render.rs::main"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
