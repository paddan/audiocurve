---
name: gortex-model-3-dirs-menuitem
description: "Work in the model +3 dirs · MenuItem area — 123 symbols across 7 files (78% cohesion)"
---

# model +3 dirs · MenuItem

123 symbols | 7 files | 78% cohesion

## When to Use

Use this skill when working on files in:
- `desktop/src/model/app.rs`
- `desktop/src/model/menu.rs`
- `desktop/src/platform/fake.rs`
- `desktop/src/platform/macos/audio.rs`
- `desktop/src/platform/macos/tray.rs`
- `desktop/src/platform/mod.rs`
- `desktop/tests/macos_system.rs`

## Key Files

| File | Symbols |
|------|---------|
| `desktop/src/model/app.rs` | app_name, bundle_id, now, a, handle_menu |
| `desktop/src/model/menu.rs` | MenuItem, build_menu, Separator, m, checked, ... |
| `desktop/src/platform/fake.rs` | self, is_playing, uid, items, realtime, ... |
| `desktop/src/platform/macos/audio.rs` | e, push |
| `desktop/src/platform/macos/tray.rs` | parent, index, visible, action_map, set_visible, ... |
| `desktop/src/platform/mod.rs` | poll_actions |
| `desktop/tests/macos_system.rs` | actions, items, out |

## Connected Communities

- **core/src +3 dirs** (6 cross-edges)
- **tests +8 dirs** (6 cross-edges)
- **platform/macos · new** (2 cross-edges)
- **core/src +1 dirs · assignment** (1 cross-edges)
- **core/src +13 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-65")
explore(operation:"context", task:"understand model +3 dirs · MenuItem", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
