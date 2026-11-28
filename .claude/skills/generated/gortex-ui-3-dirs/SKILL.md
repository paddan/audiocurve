---
name: gortex-ui-3-dirs
description: "Work in the UI +3 dirs area — 117 symbols across 7 files (85% cohesion)"
---

# UI +3 dirs

117 symbols | 7 files | 85% cohesion

## When to Use

Use this skill when working on files in:
- `AU/AudioCurveViewController.swift`
- `AU/PluginViewModel.swift`
- `AU/UI/ControlsPanel.swift`
- `AU/UI/MeterView.swift`
- `AU/UI/PluginView.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/FittingRule.swift`
- `desktop/src/ui/hearing_test.rs`

## Key Files

| File | Symbols |
|------|---------|
| `AU/AudioCurveViewController.swift` | createAudioUnit, buildUIIfReady, hosting, box, AudioCurveViewController, ... |
| `AU/PluginViewModel.swift` | view, audiogram, id, Pane |
| `AU/UI/ControlsPanel.swift` | body, confirmLimiterOff, MetersBlock, available, SliderRow, ... |
| `AU/UI/MeterView.swift` | body, enabled, y, track, labelWidth, ... |
| `AU/UI/PluginView.swift` | body, body, body, EmptyState, chart, ... |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/FittingRule.swift` | speech, CompressionMode |
| `desktop/src/ui/hearing_test.rs` | blocking_host, default_name, can_resume, output_name, m, ... |

## Connected Communities

- **tests +7 dirs** (2 cross-edges)
- **core/src +13 dirs** (2 cross-edges)
- **Sources/AudioCurveCore +3 dirs** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-7")
explore(operation:"context", task:"understand UI +3 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
