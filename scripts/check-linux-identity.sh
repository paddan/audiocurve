#!/usr/bin/env bash
# Checks the Linux desktop identity in packaging/linux/: the desktop entry, the AppStream
# metainfo, the icon sizes, and that the app id agrees everywhere (the window's Wayland app id,
# the desktop file name and StartupWMClass), so docks show AudioCurve's icon for its window.
# Needs desktop-file-utils, appstream and file.
set -euo pipefail
cd "$(dirname "$0")/.."

ID=se.lindefors.audiocurve
DIR=packaging/linux
fail() { echo "error: $*" >&2; exit 1; }

desktop-file-validate "$DIR/$ID.desktop"
appstreamcli validate --no-net --pedantic "$DIR/$ID.metainfo.xml"

grep -qx "StartupWMClass=$ID" "$DIR/$ID.desktop" || fail "StartupWMClass is not $ID"
grep -qx "Icon=$ID" "$DIR/$ID.desktop" || fail "Icon is not $ID"
grep -q "with_app_id(\"$ID\")" desktop/src/main.rs || fail "the window's app id is not $ID"
grep -q "<launchable type=\"desktop-id\">$ID.desktop</launchable>" "$DIR/$ID.metainfo.xml" \
  || fail "the metainfo does not launch $ID.desktop"

for size in 16 32 64 128 256 512; do
  png="$DIR/icons/hicolor/${size}x${size}/apps/$ID.png"
  [ -f "$png" ] || fail "missing $png"
  file "$png" | grep -q "PNG image data, $size x $size," || fail "$png is not ${size}x${size}"
done
echo "Linux identity OK"
