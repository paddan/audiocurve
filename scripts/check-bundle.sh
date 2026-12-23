#!/bin/sh
# Checks a built AudioCurve.app: the executable is there and runs on Apple silicon, the
# Info.plist has the keys the app needs, the app and the AUv3 extension in it have the version
# in the Info.plist, and the signature verifies.
#
# Usage: scripts/check-bundle.sh build/release/AudioCurve.app
set -eu

if [ $# -ne 1 ]; then
	echo "usage: $0 <AudioCurve.app>" >&2
	exit 2
fi
APP=$1
PLIST="$APP/Contents/Info.plist"
EXE="$APP/Contents/MacOS/AudioCurve"
APPEX="$APP/Contents/PlugIns/AudioCurveAU.appex"
failed=0

fail() {
	echo "FAIL: $*" >&2
	failed=1
}

plist_value() {
	/usr/libexec/PlistBuddy -c "Print :$1" "${2:-$PLIST}" 2>/dev/null
}

if [ ! -f "$EXE" ]; then
	fail "$EXE is missing"
elif ! lipo -archs "$EXE" | tr ' ' '\n' | grep -qx arm64; then
	fail "$EXE has no arm64 slice (it has: $(lipo -archs "$EXE"))"
fi

if [ ! -f "$PLIST" ]; then
	fail "$PLIST is missing"
else
	[ "$(plist_value CFBundleIdentifier)" = "se.lindefors.audiocurve" ] ||
		fail "CFBundleIdentifier is '$(plist_value CFBundleIdentifier)', not se.lindefors.audiocurve"
	[ "$(plist_value CFBundleExecutable)" = "AudioCurve" ] ||
		fail "CFBundleExecutable is '$(plist_value CFBundleExecutable)', not AudioCurve"
	[ "$(plist_value LSUIElement)" = "true" ] || fail "LSUIElement is not true"
	[ -n "$(plist_value NSAudioCaptureUsageDescription)" ] || fail "NSAudioCaptureUsageDescription is missing"
	version=$(plist_value CFBundleShortVersionString || true)
	# An app that does not know --version would start instead of answering: look for the text first.
	if [ -z "$version" ] || ! grep -aqF "AudioCurve $version" "$EXE"; then
		fail "$EXE was not built as version '$version', which CFBundleShortVersionString says"
	elif [ "$("$EXE" --version)" != "AudioCurve $version" ]; then
		fail "$EXE --version says '$("$EXE" --version)', not 'AudioCurve $version'"
	fi
	if [ -d "$APPEX" ]; then
		au_version=$(plist_value CFBundleShortVersionString "$APPEX/Contents/Info.plist" || true)
		[ "$au_version" = "$version" ] || fail "the extension is version '$au_version', the app '$version'"
	fi
fi

[ -d "$APPEX" ] || fail "$APPEX is missing"

codesign --verify --deep --strict "$APP" || fail "codesign --verify --deep --strict failed"

if [ $failed -ne 0 ]; then
	exit 1
fi
echo "OK: $APP"
