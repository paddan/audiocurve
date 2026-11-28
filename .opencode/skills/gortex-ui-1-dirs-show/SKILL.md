---
name: gortex-ui-1-dirs-show
description: "Work in the ui +1 dirs · show area — 99 symbols across 6 files (74% cohesion)"
---

# ui +1 dirs · show

99 symbols | 6 files | 74% cohesion

## When to Use

Use this skill when working on files in:
- `desktop/src/model/editing_input.rs`
- `desktop/src/ui/audiogram.rs`
- `desktop/src/ui/gain.rs`
- `desktop/src/ui/geometry.rs`
- `desktop/src/ui/theme.rs`
- `desktop/src/ui/widgets.rs`

## Key Files

| File | Symbols |
|------|---------|
| `desktop/src/model/editing_input.rs` | axis_freq, hz |
| `desktop/src/ui/audiogram.rs` | rect, editor, v, plot_rect, a, ... |
| `desktop/src/ui/gain.rs` | gain_range, ear, g, now, p, ... |
| `desktop/src/ui/geometry.rs` | min_y, Rect, v, y, max_y, ... |
| `desktop/src/ui/theme.rs` | ear_color, ear |
| `desktop/src/ui/widgets.rs` | tick_font, stroke, v, x1, primary, ... |

## Entry Points

- `desktop/src/ui/gain.rs::show`

## Connected Communities

- **model +4 dirs** (8 cross-edges)
- **model +2 dirs · slider** (5 cross-edges)
- **tests +5 dirs** (4 cross-edges)
- **ui · secondary** (2 cross-edges)
- **tests +8 dirs** (1 cross-edges)
- **ui +3 dirs** (1 cross-edges)
- **ui · draw** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-87")
explore(operation:"context", task:"understand ui +1 dirs · show", format:"gcx")
relations(operation:"usages", target:{symbol:"desktop/src/ui/gain.rs::show"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
