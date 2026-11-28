---
name: gortex-model-4-dirs
description: "Work in the model +4 dirs area — 90 symbols across 8 files (76% cohesion)"
---

# model +4 dirs

90 symbols | 8 files | 76% cohesion

## When to Use

Use this skill when working on files in:
- `core/src/editing.rs`
- `core/tests/audiogram_editing.rs`
- `desktop/src/model/editing_input.rs`
- `desktop/src/model/editor.rs`
- `desktop/src/ui/audiogram.rs`
- `desktop/src/ui/geometry.rs`
- `desktop/tests/editing_input.rs`
- `desktop/tests/ui_plots.rs`

## Key Files

| File | Symbols |
|------|---------|
| `core/src/editing.rs` | y, db_hl_at_y, plot_height |
| `core/tests/audiogram_editing.rs` | y_mapping |
| `desktop/src/model/editing_input.rs` | x, h, fine, x, now, ... |
| `desktop/src/model/editor.rs` | TrimSelection, ear, band, set_gain_ears, ears |
| `desktop/src/ui/audiogram.rs` | ui, resp, gain_range, fine_drag, now, ... |
| `desktop/src/ui/geometry.rs` | width, new, hit, x, width, ... |
| `desktop/tests/editing_input.rs` | trim_drag_is_clamped_to_20, threshold, p, drag_on_empty_frequency_adds_point_on_active_ear, f, ... |
| `desktop/tests/ui_plots.rs` | f, db, h, audiogram_pos |

## Entry Points

- `desktop/tests/editing_input.rs::drag_on_empty_frequency_adds_point_on_active_ear`
- `desktop/tests/editing_input.rs::drag_on_existing_point_selects_it_and_keeps_grab_offset`
- `desktop/tests/editing_input.rs::geometry_round_trips_frequency_and_db`

## Connected Communities

- **model +2 dirs · key** (9 cross-edges)
- **tests +5 dirs** (6 cross-edges)
- **ui +1 dirs · show** (5 cross-edges)
- **core/src +2 dirs · sel** (3 cross-edges)
- **store +3 dirs · Editor** (2 cross-edges)
- **model +2 dirs · Pane** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-98")
explore(operation:"context", task:"understand model +4 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"desktop/tests/editing_input.rs::drag_on_empty_frequency_adds_point_on_active_ear"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
