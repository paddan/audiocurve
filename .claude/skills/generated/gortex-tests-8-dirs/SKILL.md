---
name: gortex-tests-8-dirs
description: "Work in the tests +8 dirs area — 209 symbols across 22 files (73% cohesion)"
---

# tests +8 dirs

209 symbols | 22 files | 73% cohesion

## When to Use

Use this skill when working on files in:
- `core/src/route/controller.rs`
- `core/src/store/mod.rs`
- `core/tests/profile_store.rs`
- `desktop/src/main.rs`
- `desktop/src/model/app.rs`
- `desktop/src/model/levels.rs`
- `desktop/src/platform/fake.rs`
- `desktop/src/platform/macos/migrate.rs`
- `desktop/src/screenshots.rs`
- `desktop/src/ui/main_window.rs`
- `desktop/src/ui/profile_menu.rs`
- `desktop/src/ui/settings.rs`
- `desktop/src/ui/theme.rs`
- `desktop/tests/app_model.rs`
- `desktop/tests/fake_platform.rs`
- `desktop/tests/macos_system.rs`
- `desktop/tests/macos_tone.rs`
- `desktop/tests/menu_model.rs`
- `desktop/tests/migrate_swift.rs`
- `desktop/tests/ui_hearing_settings.rs`
- `desktop/tests/ui_main_window.rs`
- `desktop/tests/ui_plots.rs`

## Key Files

| File | Symbols |
|------|---------|
| `core/src/route/controller.rs` | invalidate, now |
| `core/src/store/mod.rs` | new, root, load_assignments, save_assignments, assignments_path, ... |
| `core/tests/profile_store.rs` | assignments_round_trip |
| `desktop/src/main.rs` | on_exit |
| `desktop/src/model/app.rs` | now, load_profile, testing, engine, editor, ... |
| `desktop/src/model/levels.rs` | to_settings |
| `desktop/src/platform/fake.rs` | dock_icon, fail_next_builds, tray_icons, n, running_route_id, ... |
| `desktop/src/platform/macos/migrate.rs` | defaults, store, run |
| `desktop/src/screenshots.rs` | settle, advance, t, m |
| `desktop/src/ui/main_window.rs` | ui, m, status_line, now |
| `desktop/src/ui/profile_menu.rs` | m, use_on_current_output, ui |
| `desktop/src/ui/settings.rs` | contents, ui, show, m, focus, ... |
| `desktop/src/ui/theme.rs` | positive, v |
| `desktop/tests/app_model.rs` | starts_running_on_the_current_output, m, output_switch_saves_unsaved_edits_first, levels_on_an_assigned_output_are_saved_after_half_a_second, name, ... |
| `desktop/tests/fake_platform.rs` | emitted_events_are_polled_once, fake_route_builds_tears_down_and_fails_on_request |
| `desktop/tests/macos_system.rs` | the_app_menu_settings_item_opens_settings_whatever_the_tray_menu |
| `desktop/tests/macos_tone.rs` | drop |
| `desktop/tests/menu_model.rs` | profile_submenu_checks_the_assigned_profile, remembered_output_is_marked_not_connected, items, items, menu_has_the_sketched_layout, ... |
| `desktop/tests/migrate_swift.rs` | unwritable_store_keeps_the_key |
| `desktop/tests/ui_hearing_settings.rs` | m, lang, model, settings_hides_launch_at_login_in_foreground_mode, settings_harness |
| `desktop/tests/ui_main_window.rs` | latched_engine_failure_offers_try_again, settle, t, m |
| `desktop/tests/ui_plots.rs` | model |

## Entry Points

- `desktop/tests/app_model.rs::output_switch_saves_a_never_saved_profile_as_unsaved`
- `desktop/tests/app_model.rs::second_engine_failure_within_10s_latches_and_try_again_recovers`
- `desktop/tests/app_model.rs::levels_on_an_assigned_output_are_saved_after_half_a_second`
- `desktop/tests/app_model.rs::output_switch_saves_unsaved_edits_first`
- `desktop/tests/app_model.rs::quit_tears_down_first`

## Connected Communities

- **store +3 dirs · flat** (19 cross-edges)
- **tests +7 dirs** (16 cross-edges)
- **store +3 dirs · Editor** (14 cross-edges)
- **core/src +1 dirs · assignment** (14 cross-edges)
- **tests +4 dirs** (8 cross-edges)
- **desktop/src +2 dirs** (6 cross-edges)
- **model +1 dirs · Levels** (5 cross-edges)
- **core/src +2 dirs · InstanceHeartbeat** (5 cross-edges)
- **route** (5 cross-edges)
- **tests +3 dirs** (5 cross-edges)
- **core/src +13 dirs** (4 cross-edges)
- **dsp/src +6 dirs** (3 cross-edges)
- **tests +2 dirs · validate** (2 cross-edges)
- **model +3 dirs · MenuItem** (2 cross-edges)
- **ui · show** (2 cross-edges)
- **ui · secondary** (2 cross-edges)
- **platform/macos · reads_flags_and_pending_data_fr…** (2 cross-edges)
- **tests +2 dirs · Lang** (2 cross-edges)
- **model · AutoLevel** (1 cross-edges)
- **store +1 dirs** (1 cross-edges)
- **model · AutoLevelUi** (1 cross-edges)
- **core/src +3 dirs** (1 cross-edges)
- **model +3 dirs · TrayIconState** (1 cross-edges)
- **tests +6 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-96")
explore(operation:"context", task:"understand tests +8 dirs", format:"gcx")
relations(operation:"usages", target:{symbol:"desktop/tests/app_model.rs::output_switch_saves_a_never_saved_profile_as_unsaved"}, format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
