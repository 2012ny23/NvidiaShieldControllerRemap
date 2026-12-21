#!/usr/bin/env bash
# Packs browser/chrome into dist/browser/NvidiaShieldControllerRemap-Chrome-<version>.zip. The files are at
# the top of the zip, because Windows and macOS put them in a folder named after the zip, which Chrome, Edge, Brave or Arc load with "Load unpacked" (developer mode).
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
mkdir -p "$OUT"
cp browser/chrome/manifest.json browser/chrome/*.js browser/chrome/*.html browser/chrome/*.css "$STAGE/"
cp -R browser/chrome/icons "$STAGE/"
cp browser/chrome/README.md LICENSE "$STAGE/"
rm -f "$OUT/$NAME.zip"
(cd "$STAGE" && zip -q -r -X "$OUT/$NAME.zip" .)
echo "built $OUT/$NAME.zip"
