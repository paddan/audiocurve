---
name: gortex-store-3-dirs-flat
description: "Work in the store +3 dirs · flat area — 129 symbols across 8 files (79% cohesion)"
---

# store +3 dirs · flat

129 symbols | 8 files | 79% cohesion

## When to Use

Use this skill when working on files in:
- `core/src/store/files.rs`
- `core/src/store/mod.rs`
- `core/src/store/names.rs`
- `core/src/store/types.rs`
- `core/tests/profile_store.rs`
- `desktop/src/i18n.rs`
- `desktop/src/model/app.rs`
- `desktop/src/model/editor.rs`

## Key Files

| File | Symbols |
|------|---------|
| `core/src/store/files.rs` | T, read, T, path, version, ... |
| `core/src/store/mod.rs` | list, EmptyName, remove_heartbeat, name, n, ... |
| `core/src/store/names.rs` | taken, unique_clean_name, b, a, raw, ... |
| `core/src/store/types.rs` | name, measurement, modified, SavedProfile, profile, ... |
| `core/tests/profile_store.rs` | measurement_round_trips, duplicate_naming, unique_name_appends_suffix, delete_removes, duplicate_uses_injected_copy_name, ... |
| `desktop/src/i18n.rs` | lang, args, trf, source |
| `desktop/src/model/app.rs` | follow_output |
| `desktop/src/model/editor.rs` | finish, rename, id, save_measured, m, ... |

## Entry Points

- `core/tests/profile_store.rs::corrupt_and_wrong_version_files_are_skipped`
- `core/tests/profile_store.rs::unique_name_truncates_before_suffix`
- `core/tests/profile_store.rs::rename_including_to_own_name`

## Connected Communities

- **tests +2 dirs · validate** (4 cross-edges)
- **tests +5 dirs** (3 cross-edges)
- **tests +8 dirs** (3 cross-edges)
- **store +3 dirs · Editor** (3 cross-edges)
- **hearing_test +5 dirs** (1 cross-edges)
- **core/src +1 dirs · assignment** (1 cross-edges)
- **tests +2 dirs · Lang** (1 cross-edges)
- **model +1 dirs · Levels** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-42")
explore(operation:"context", task:"understand store +3 dirs · flat", format:"gcx")
relations(operation:"usages", target:{symbol:"core/tests/profile_store.rs::corrupt_and_wrong_version_files_are_skipped"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
