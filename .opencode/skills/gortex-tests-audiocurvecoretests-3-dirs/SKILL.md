---
name: gortex-tests-audiocurvecoretests-3-dirs
description: "Work in the Tests/AudioCurveCoreTests +3 dirs area — 108 symbols across 11 files (90% cohesion)"
---

# Tests/AudioCurveCoreTests +3 dirs

108 symbols | 11 files | 90% cohesion

## When to Use

Use this skill when working on files in:
- `AU/PluginViewModel.swift`
- `AU/UI/GainView.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/Bands.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/FittingRule.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/PluginState.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/ActiveOutputsTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/FittingRuleTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/LayoutTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/PluginStateTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/ProfileStoreTests.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/TestFixtures.swift`

## Key Files

| File | Symbols |
|------|---------|
| `AU/PluginViewModel.swift` | fitting, fittings |
| `AU/UI/GainView.swift` | hit |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/Bands.swift` | crossovers, count, Bands, centers |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/FittingRule.swift` | maxRatio, BandFitting.<init>, gSoft, tn, lo, ... |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/PluginState.swift` | key, resolve, version, profile, empty, ... |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/ActiveOutputsTests.swift` | paramsCarryActiveFlag |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/FittingRuleTests.swift` | gainCurveMatchesRust, PrescriptionCase, blendIsLinearInGains, limiterFlagPassesThrough, normalHearingIsUnity, ... |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/LayoutTests.swift` | bands |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/PluginStateTests.swift` | missingDataYieldsNilProfile, resolveKeepsCurrentWhenHostHasNoProfile, resolvePrefersHostProfile, corruptDataYieldsNilProfile, roundTrip, ... |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/ProfileStoreTests.swift` | overwriteReplacesProfileAndUpdatesModified, saveNewAndListRoundTrip, workingCopyRoundTrip, duplicateNaming |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/TestFixtures.swift` | exampleProfile |

## Connected Communities

- **Sources/AudioCurveCore +3 dirs** (5 cross-edges)
- **AudioCurveCore · tempStore** (4 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-19")
explore(operation:"context", task:"understand Tests/AudioCurveCoreTests +3 dirs", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
