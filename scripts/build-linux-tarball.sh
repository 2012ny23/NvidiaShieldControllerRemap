#!/usr/bin/env bash
# Builds the generic / SteamOS tarball.
#   usage: scripts/build-linux-tarball.sh <nvidiashieldcontrollerremap-binary> <arch> <version> <outdir>
set -euo pipefail
BIN="$1"; ARCH="$2"; VERSION="$3"; OUT="$4"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
NAME="nvidiashieldcontrollerremap-${VERSION}-linux-${ARCH}"
WORK="$(mktemp -d)"; trap 'rm -rf "$WORK"' EXIT
D="$WORK/$NAME"
install -Dm755 "$BIN" "$D/nvidiashieldcontrollerremap"
install -Dm755 "$ROOT/installers/linux/steamos/install.sh" "$D/install.sh"
cp -r "$ROOT/installers/linux/common" "$D/common"
cp "$ROOT/README.md" "$ROOT/LICENSE" "$D/"
cp "$ROOT/docs/installation.md" "$ROOT/docs/troubleshooting.md" "$D/"
mkdir -p "$OUT"
tar -C "$WORK" -czf "$OUT/$NAME.tar.gz" "$NAME"
