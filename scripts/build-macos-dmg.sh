#!/usr/bin/env bash
# One command on a Mac: builds NvidiaShieldControllerRemap and packs it into a styled disk image.
#
#   scripts/build-macos-dmg.sh              Apple Silicon build
#   scripts/build-macos-dmg.sh --universal  Apple Silicon + Intel in one binary
#
# Result: dist/macos/NvidiaShieldControllerRemap-<version>-macOS-<AppleSilicon|Universal>.dmg
# Needs: Xcode Command Line Tools and Rust (https://rustup.rs). Python 3 + internet are used
# for the window layout (dmgbuild, pinned by hash); without them you get a plain disk image.
# Signing, notarization and the virtual-controller entitlement use the environment variables
# described in scripts/build-macos-pkg.sh. Without them you get a build for this Mac.
set -euo pipefail
[ "$(uname -s)" = Darwin ] || { echo "Run this on a Mac." >&2; exit 1; }
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
# shellcheck source=scripts/lib-macos.sh
. "$ROOT/scripts/lib-macos.sh"

UNIVERSAL=0
for arg in "$@"; do
  case "$arg" in
    --universal) UNIVERSAL=1 ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "unknown option: $arg (try --help)" >&2; exit 2 ;;
  esac
done

if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  # shellcheck disable=SC1091
  . "$HOME/.cargo/env"
fi
command -v cargo >/dev/null 2>&1 || { echo "Rust is not installed. Get it from https://rustup.rs and run this again." >&2; exit 1; }
xcode-select -p >/dev/null 2>&1 || { echo "Install the Xcode Command Line Tools first: xcode-select --install" >&2; exit 1; }

VERSION="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)"
[ -n "$VERSION" ] || { echo "could not read the version from Cargo.toml" >&2; exit 1; }
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

TARGETS="aarch64-apple-darwin"
FLAVOUR=AppleSilicon
if [ "$UNIVERSAL" = 1 ]; then TARGETS="aarch64-apple-darwin x86_64-apple-darwin"; FLAVOUR=Universal; fi
echo "==> Building NvidiaShieldControllerRemap $VERSION ($FLAVOUR)"
if command -v rustup >/dev/null 2>&1; then
  # shellcheck disable=SC2086
  rustup target add $TARGETS >/dev/null
fi
for t in $TARGETS; do
  cargo build --release --locked -p nvidiashieldcontrollerremap --target "$t"
done
if [ "$UNIVERSAL" = 1 ]; then
  lipo -create -output "$WORK/nvidiashieldcontrollerremap" \
    target/aarch64-apple-darwin/release/nvidiashieldcontrollerremap target/x86_64-apple-darwin/release/nvidiashieldcontrollerremap
else
  cp target/aarch64-apple-darwin/release/nvidiashieldcontrollerremap "$WORK/nvidiashieldcontrollerremap"
fi

echo "==> Building the installer package"
"$ROOT/scripts/build-macos-pkg.sh" "$WORK/nvidiashieldcontrollerremap" "$VERSION" "$WORK/pkg"
KIND=limited
if [ -n "${MACOS_PROVISIONING_PROFILE:-}" ]; then KIND=full; fi

echo "==> Preparing the disk image"
STAGE="$WORK/stage"
ART="$WORK/art"
mkdir -p "$STAGE" "$ART"
cp "$WORK/pkg/NvidiaShieldControllerRemap-$VERSION-macOS.pkg" "$STAGE/Install NvidiaShieldControllerRemap.pkg"
render_variant installers/macos/dmg/ReadMe.html "$KIND" "$VERSION" > "$STAGE/Read Me.html"
make_applet installers/macos/applets/uninstall.applescript "$STAGE/Uninstall NvidiaShieldControllerRemap.app" \
  com.nvidiashieldcontrollerremap.uninstall "$VERSION" installers/macos/art/UninstallIcon.icns installers/macos/uninstall.sh
cp "installers/macos/dmg/background-$KIND.png" "$ART/background.png"
cp "installers/macos/dmg/background-$KIND@2x.png" "$ART/background@2x.png"
cp installers/macos/art/AppIcon.icns "$ART/VolumeIcon.icns"

OUT="$ROOT/dist/macos"
DMG="$OUT/NvidiaShieldControllerRemap-$VERSION-macOS-$FLAVOUR.dmg"
mkdir -p "$OUT"
rm -f "$DMG"
styled=0
if command -v python3 >/dev/null 2>&1 && python3 -m venv "$WORK/venv" >/dev/null 2>&1 \
   && "$WORK/venv/bin/python" -m pip install --quiet --disable-pip-version-check --require-hashes \
        -r installers/macos/dmg/requirements.txt; then
  if "$WORK/venv/bin/python" -m dmgbuild -s installers/macos/dmg/settings.py \
       -D stage="$STAGE" -D art="$ART" "NvidiaShieldControllerRemap" "$DMG"; then
    styled=1
  fi
fi
if [ "$styled" = 0 ]; then
  echo "WARNING: the window layout tool was not available; creating a plain disk image instead." >&2
  rm -f "$DMG"
  hdiutil create -volname NvidiaShieldControllerRemap -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
fi
if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then
  codesign --force --timestamp --sign "$MACOS_SIGN_IDENTITY" "$DMG"
fi
if [ -n "${MACOS_NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$DMG" --keychain-profile "$MACOS_NOTARY_PROFILE" --wait
  xcrun stapler staple "$DMG"
fi
hdiutil verify "$DMG" >/dev/null
echo
echo "Done: $DMG"
if [ "$KIND" = limited ]; then
  echo "This build cannot create the Xbox controller (no Apple entitlement) - see Read Me in the disk image."
fi
open -R "$DMG" 2>/dev/null || true
