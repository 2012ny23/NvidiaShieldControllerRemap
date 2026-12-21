#!/usr/bin/env bash
# Packs browser/chrome into dist/browser/NvidiaShieldControllerRemap-Chrome-<version>.zip. It unzips to a
# folder that Chrome, Edge, Brave or Arc load with "Load unpacked" (developer mode).
# Fails if the extension's version does not match Cargo.toml.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)"
MANIFEST_VERSION="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' browser/chrome/manifest.json | head -n 1)"
CORE_VERSION="$(sed -n "s/^  const VERSION = '\([^']*\)';/\1/p" browser/chrome/core.js)"
if [ "$MANIFEST_VERSION" != "$VERSION" ] || [ "$CORE_VERSION" != "$VERSION" ]; then
  echo "version mismatch: Cargo.toml $VERSION, manifest.json $MANIFEST_VERSION, core.js $CORE_VERSION" >&2
  exit 1
fi
OUT="$ROOT/dist/browser"
NAME="NvidiaShieldControllerRemap-Chrome-$VERSION"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/$NAME" "$OUT"
cp browser/chrome/manifest.json browser/chrome/*.js browser/chrome/*.html browser/chrome/*.css "$STAGE/$NAME/"
cp -R browser/chrome/icons "$STAGE/$NAME/"
cp browser/chrome/README.md LICENSE "$STAGE/$NAME/"
rm -f "$OUT/$NAME.zip"
(cd "$STAGE" && zip -q -r -X "$OUT/$NAME.zip" "$NAME")
echo "built $OUT/$NAME.zip"
