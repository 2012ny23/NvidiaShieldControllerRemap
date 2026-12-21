#!/usr/bin/env bash
# Builds the Arch Linux package from this checkout. Run as root in Arch (CI container).
#   usage: scripts/build-arch.sh <version> <outdir>
set -euo pipefail
V="$1"; OUT="$2"
cd "$(dirname "$0")/.."
B="$(mktemp -d)"
id builder >/dev/null 2>&1 || useradd -m builder
cp installers/linux/arch/* "$B/"
tar --transform "s,^\\.,NvidiaShieldControllerRemap-$V," --exclude=./target --exclude=./.git --exclude=./dist \
    -czf "$B/NvidiaShieldControllerRemap-$V.tar.gz" .
sed -i "s/^pkgver=.*/pkgver=$V/; s|^source=.*|source=(\"NvidiaShieldControllerRemap-\${pkgver}.tar.gz\")|" "$B/PKGBUILD"
chown -R builder "$B"
(cd "$B" && sudo -u builder makepkg --noconfirm -f)
mkdir -p "$OUT"
cp "$B"/nvidiashieldcontrollerremap-"$V"-*.pkg.tar.zst "$OUT/"
