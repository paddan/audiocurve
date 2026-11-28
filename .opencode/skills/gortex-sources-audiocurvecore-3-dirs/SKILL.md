---
name: gortex-sources-audiocurvecore-3-dirs
description: "Work in the Sources/AudioCurveCore +3 dirs area — 214 symbols across 13 files (88% cohesion)"
---

# Sources/AudioCurveCore +3 dirs

214 symbols | 13 files | 88% cohesion

## When to Use

Use this skill when working on files in:
- `AU/PluginViewModel.swift`
- `AU/UI/GainView.swift`
- `AU/UI/SpectrumView.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/ActiveOutputs.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/Audiogram.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/AudiogramEditing.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/HearingProfile.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/OutputAssignments.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/AudiogramEditingTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/FittingRuleTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/HearingProfileTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/TestCalibrationTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/TestFixtures.swift`

## Key Files

| File | Symbols |
|------|---------|
| `AU/PluginViewModel.swift` | single, point, DragTarget, paramObserver, saved, ... |
| `AU/UI/GainView.swift` | both, fits, label, Snapshot, trimSelection, ... |
| `AU/UI/SpectrumView.swift` | mpo, data, ears, shownEars, Snapshot |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/ActiveOutputs.swift` | isActive, contains |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/Audiogram.swift` | points, frequencyHz, AudiogramPoint.<init>, AudiogramPoint, thresholdDBHL, ... |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/AudiogramEditing.swift` | ear, nudge, other, best, AudiogramEditing, ... |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/HearingProfile.swift` | validate, flat, setAudiogram, zeros, left, ... |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/OutputAssignments.swift` | prune |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/AudiogramEditingTests.swift` | threshold, snapCoarseAndFine, setValueIgnoresNonStandardFrequency, deleteRespectsMinimum, yMapping, ... |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/FittingRuleTests.swift` | flatAudiogram, interpolationLogFrequency |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/HearingProfileTests.swift` | audiogramAccessors |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/TestCalibrationTests.swift` | conversionRoundTrips |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/TestFixtures.swift` | audiogram |

## Connected Communities

- **Tests/AudioCurveCoreTests +3 dirs** (5 cross-edges)
- **AU +1 dirs · AudioCurveAudioUnit** (2 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-12")
explore(operation:"context", task:"understand Sources/AudioCurveCore +3 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
