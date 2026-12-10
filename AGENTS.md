# AudioCurve

- Build, test and layout: see README.md. `make test` runs all tests.
- Extension views (`AU/`) use `@ViewState`, never `@State`: the macOS 27 SDK makes `@State` a macro whose plugin ships only with Xcode, and `make release` stops on it.
