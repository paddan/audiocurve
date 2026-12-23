#!/usr/bin/env bash
# Installs the Linux packages in clean containers of the target distributions and checks that
# every library the binary needs resolves and that it was built with a version:
#   scripts/test-linux-packages.sh [DIR]      (default: build/linux)
# - the .deb on Debian 12 and Ubuntu 24.04: install, then install a second copy with a higher
#   version over it (an upgrade); the .rpm on Fedora 41: install, then reinstall over itself;
# - the AppImage on Ubuntu 24.04: extract it and check its binary.
# Needs docker or podman. The packages must match the host architecture.
set -euo pipefail
cd "$(dirname "$0")/.."
DIR=$(cd "${1:-build/linux}" && pwd)
ENGINE=$(command -v docker || command -v podman) || { echo "error: needs docker or podman" >&2; exit 1; }

DEB=$(ls "$DIR"/audiocurve_*.deb)
RPM=$(ls "$DIR"/audiocurve-*.rpm)
APPIMAGE=$(ls "$DIR"/AudioCurve-*.AppImage 2>/dev/null || true)

# Prints the libraries the binary cannot find and fails if there are any.
LDD_CHECK='missing=$(ldd "$BIN" | grep "not found" || true); if [ -n "$missing" ]; then echo "$missing"; exit 1; fi
"$BIN" --version | grep -E "^AudioCurve [0-9]"'

run() { # image, script
  echo "== $1"
  "$ENGINE" run --rm -v "$DIR:/pkg:ro" "$1" bash -euo pipefail -c "$2"
}

for image in debian:12 ubuntu:24.04; do
  run "$image" "
    export DEBIAN_FRONTEND=noninteractive
    apt-get -qq update >/dev/null
    apt-get -qq install -y /pkg/$(basename "$DEB") >/dev/null
    BIN=/usr/bin/audiocurve; $LDD_CHECK
    test -f /usr/share/applications/se.lindefors.audiocurve.desktop
    test -f /usr/share/icons/hicolor/256x256/apps/se.lindefors.audiocurve.png
    # An upgrade: the same package with a higher version.
    apt-get -qq install -y dpkg-dev >/dev/null
    mkdir /tmp/up && cd /tmp/up && dpkg-deb -R /pkg/$(basename "$DEB") x
    sed -i 's/^Version: .*/Version: 999.0.0/' x/DEBIAN/control && dpkg-deb -b x up.deb >/dev/null
    apt-get -qq install -y ./up.deb >/dev/null
    dpkg-query -W -f='\${Version}\n' audiocurve | grep -qx 999.0.0
    echo ok"
done

run fedora:41 "
  dnf -q -y install /pkg/$(basename "$RPM") >/dev/null
  BIN=/usr/bin/audiocurve; $LDD_CHECK
  test -f /usr/share/applications/se.lindefors.audiocurve.desktop
  test -f /usr/share/icons/hicolor/256x256/apps/se.lindefors.audiocurve.png
  # Reinstalling over itself replaces every file (an upgrade path for the same files).
  rpm -U --replacepkgs /pkg/$(basename "$RPM")
  rpm -q audiocurve
  echo ok"

if [ -n "$APPIMAGE" ]; then
  run ubuntu:24.04 "
    export DEBIAN_FRONTEND=noninteractive
    apt-get -qq update >/dev/null
    apt-get -qq install -y libpipewire-0.3-0t64 libxkbcommon0 libwayland-client0 libwayland-cursor0 libwayland-egl1 >/dev/null
    cd /tmp && cp /pkg/$(basename "$APPIMAGE") a.AppImage && chmod +x a.AppImage
    ./a.AppImage --appimage-extract >/dev/null
    BIN=squashfs-root/usr/bin/audiocurve; $LDD_CHECK
    test -x squashfs-root/AppRun
    echo ok"
fi
echo "All package tests passed"
