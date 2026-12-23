#!/usr/bin/env bash
# Builds the Linux app once and packages it: build/linux/audiocurve_<v>_<arch>.deb,
# audiocurve-<v>-1.<arch>.rpm and AudioCurve-<v>-<arch>.AppImage, plus the staged AppDir.
#   scripts/package-linux.sh [VERSION]     (default: MARKETING_VERSION in project.yml)
# Run on the oldest supported base, Debian 12 (CI does: .github/workflows/release.yml). Needs
# Rust, cargo-deb and cargo-generate-rpm; the AppImage step downloads appimagetool.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD

[ "$(uname -s)" = Linux ] || { echo "error: run this on Linux" >&2; exit 1; }
ARCH=$(uname -m)
case "$ARCH" in
  x86_64) DEB_ARCH=amd64 ;;
  aarch64) DEB_ARCH=arm64 ;;
  *) echo "error: unsupported architecture $ARCH" >&2; exit 1 ;;
esac
VERSION=${1:-$(sed -n 's/^ *MARKETING_VERSION: *"\{0,1\}\([^"]*\)"\{0,1\} *$/\1/p' project.yml)}
[ -n "$VERSION" ] || { echo "error: no version" >&2; exit 1; }
# Package versions may not contain '-' (pre-release builds are 0.0.0-<sha> in CI).
PKG_VERSION=${VERSION//-/\~}

OUT=$ROOT/build/linux
rm -rf "$OUT"
mkdir -p "$OUT"

(cd desktop && AUDIOCURVE_VERSION="$VERSION" cargo build --release --locked)

(cd desktop && cargo deb --no-build --deb-version "$PKG_VERSION" --output "$OUT/audiocurve_${PKG_VERSION}_${DEB_ARCH}.deb")
(cd desktop && cargo generate-rpm --set-metadata "version = \"$PKG_VERSION\"" --output "$OUT/audiocurve-${PKG_VERSION}-1.${ARCH}.rpm")

# The AppDir: the same files as the packages, under usr/.
APPDIR=$OUT/AppDir
install -Dm755 desktop/target/release/audiocurve "$APPDIR/usr/bin/audiocurve"
install -Dm644 packaging/linux/se.lindefors.audiocurve.desktop "$APPDIR/usr/share/applications/se.lindefors.audiocurve.desktop"
install -Dm644 packaging/linux/se.lindefors.audiocurve.metainfo.xml "$APPDIR/usr/share/metainfo/se.lindefors.audiocurve.appdata.xml"
for icon in packaging/linux/icons/hicolor/*/apps/se.lindefors.audiocurve.png; do
  install -Dm644 "$icon" "$APPDIR/usr/share/${icon#packaging/linux/}"
done

# The AppImage: AppRun, the desktop entry and the icon at the AppDir's root, as appimagetool
# wants them. PipeWire, Mesa, Vulkan, Wayland and X11 come from the system, not the image.
install -Dm755 packaging/linux/AppRun "$APPDIR/AppRun"
cp packaging/linux/se.lindefors.audiocurve.desktop "$APPDIR/"
cp packaging/linux/icons/hicolor/256x256/apps/se.lindefors.audiocurve.png "$APPDIR/"

# appimagetool and the AppImage runtime, pinned by version and sha256.
TOOLS=$ROOT/build/appimage-tools
fetch() { # url, sha256, file
  [ -f "$3" ] && echo "$2  $3" | sha256sum -c --quiet - 2>/dev/null && return
  mkdir -p "$(dirname "$3")"
  curl -fsSL -o "$3" "$1"
  echo "$2  $3" | sha256sum -c --quiet -
}
case "$ARCH" in
  x86_64)
    TOOL_SHA=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    RUNTIME_SHA=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
  aarch64)
    TOOL_SHA=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    RUNTIME_SHA=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
esac
fetch "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$ARCH.AppImage" \
  "$TOOL_SHA" "$TOOLS/appimagetool-$ARCH.AppImage"
fetch "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$ARCH" \
  "$RUNTIME_SHA" "$TOOLS/runtime-$ARCH"
chmod +x "$TOOLS/appimagetool-$ARCH.AppImage"
# CI containers have no FUSE: run the tool extracted.
ARCH=$ARCH "$TOOLS/appimagetool-$ARCH.AppImage" --appimage-extract-and-run --no-appstream \
  --runtime-file "$TOOLS/runtime-$ARCH" "$APPDIR" "$OUT/AudioCurve-${VERSION}-${ARCH}.AppImage"

ls -l "$OUT"
