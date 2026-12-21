#!/usr/bin/env bash
# Builds a .deb from a compiled binary.
#   usage: scripts/build-deb.sh <nvidiashieldcontrollerremap-binary> <arch: amd64|arm64> <version> <outdir>
set -euo pipefail
BIN="$1"; ARCH="$2"; VERSION="$3"; OUT="$4"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$(mktemp -d)"; trap 'rm -rf "$WORK"' EXIT
PKG="$WORK/pkg"
"$ROOT/scripts/stage-linux.sh" "$BIN" "$PKG"
install -d "$PKG/DEBIAN"
install -m755 "$ROOT"/installers/linux/debian/{postinst,prerm,postrm} "$PKG/DEBIAN/"
echo "/etc/nvidiashieldcontrollerremap/config.toml" > "$PKG/DEBIAN/conffiles"
SIZE=$(du -sk "$PKG" | cut -f1)
cat > "$PKG/DEBIAN/control" <<CTRL
Package: nvidiashieldcontrollerremap
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Depends: acl, systemd, udev | systemd-udev
Installed-Size: ${SIZE}
Maintainer: NvidiaShieldControllerRemap contributors <noreply@example.invalid>
Homepage: https://github.com/yekkarneil-coder/NvidiaShieldControllerRemap
Description: NVIDIA SHIELD controller as an Xbox-compatible controller
 Runs as a background service that reads the NVIDIA SHIELD controller (2017, P2920)
 over USB or Bluetooth, presents an Xbox 360-compatible virtual controller (uinput,
 xpad-compatible) to games, Steam and Proton, and hides the physical controller so
 games see exactly one controller.
CTRL
mkdir -p "$OUT"
dpkg-deb --root-owner-group --build "$PKG" "$OUT/nvidiashieldcontrollerremap_${VERSION}_${ARCH}.deb"
