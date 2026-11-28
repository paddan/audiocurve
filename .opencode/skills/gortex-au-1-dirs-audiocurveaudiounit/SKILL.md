---
name: gortex-au-1-dirs-audiocurveaudiounit
description: "Work in the AU +1 dirs · AudioCurveAudioUnit area — 167 symbols across 6 files (92% cohesion)"
---

# AU +1 dirs · AudioCurveAudioUnit

167 symbols | 6 files | 92% cohesion

## When to Use

Use this skill when working on files in:
- `AU/AudioCurveAudioUnit.swift`
- `AU/AudioCurveViewController.swift`
- `AU/Parameters.swift`
- `AU/PluginViewModel.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/OutputAssignments.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/PluginChannel.swift`

## Key Files

| File | Symbols |
|------|---------|
| `AU/AudioCurveAudioUnit.swift` | shouldChange, setAssignments, startHeartbeat, flushLevelsSave, flushAutosave, ... |
| `AU/AudioCurveViewController.swift` | unit, AudioUnitBox |
| `AU/Parameters.swift` | outputGain, isLevel, tone, mpo, subscript, ... |
| `AU/PluginViewModel.swift` | setOutput, startMeters, MainActor, setMode, set, ... |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/OutputAssignments.swift` | strength, outputGainDB, mpoDBFS, LevelSettings.<init>, LevelSettings, ... |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/PluginChannel.swift` | AppIdentity, bundleID |

## Connected Communities

- **AU · Ticker** (1 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-0")
explore(operation:"context", task:"understand AU +1 dirs · AudioCurveAudioUnit", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
