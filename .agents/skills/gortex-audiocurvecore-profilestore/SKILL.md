---
name: gortex-audiocurvecore-profilestore
description: "Work in the AudioCurveCore · ProfileStore area — 76 symbols across 3 files (91% cohesion)"
---

# AudioCurveCore · ProfileStore

76 symbols | 3 files | 91% cohesion

## When to Use

Use this skill when working on files in:
- `Packages/AudioCurveCore/Sources/AudioCurveCore/InstanceHeartbeat.swift`
- `Packages/AudioCurveCore/Sources/AudioCurveCore/ProfileStore.swift`
- `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/InstanceHeartbeatTests.swift`

## Key Files

| File | Symbols |
|------|---------|
| `Packages/AudioCurveCore/Sources/AudioCurveCore/InstanceHeartbeat.swift` | pid, live, staleAfter, hostBundleID, active, ... |
| `Packages/AudioCurveCore/Sources/AudioCurveCore/ProfileStore.swift` | defaultCopyName, workingCopyURL, assignmentsURL, taken, head, ... |
| `Packages/AudioCurveCore/Tests/AudioCurveCoreTests/InstanceHeartbeatTests.swift` | liveBeatsAreSortedByHost, staleAndInactiveBeatsAreIgnored, heartbeatsRoundTripThroughTheStore, pruneRemovesLongDeadBeats |

## Connected Communities

- **Sources/AudioCurveCore +3 dirs** (4 cross-edges)
- **Sources/AudioCurveCore +2 dirs** (2 cross-edges)

## How to Explore

```
analyze(operation:"communities", id:"community-16")
explore(operation:"context", task:"understand AudioCurveCore · ProfileStore", format:"gcx")
```

_`format: "gcx"` returns the [GCX1 compact wire format](../../docs/wire-format.md) — round-trippable, ~27% fewer tokens than JSON. Drop it for JSON output; agents using `@gortex/wire` or the Go `github.com/gortexhq/gcx-go` package decode either._
