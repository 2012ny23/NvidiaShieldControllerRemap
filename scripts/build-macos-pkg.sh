#!/usr/bin/env bash
# Builds NvidiaShieldControllerRemap-<version>-macOS.pkg from a macOS binary (arm64, x86_64 or universal).
#   usage: scripts/build-macos-pkg.sh <binary> <version> <outdir>
# macOS only. scripts/build-macos-dmg.sh runs this and wraps the result in a disk image.
#
# The package installs:
#   /Library/Application Support/NvidiaShieldControllerRemap/NvidiaShieldControllerRemap.app   background agent (the binary)
#   /Library/LaunchAgents/com.nvidiashieldcontrollerremap.agent.plist           starts it at every login
#   /Applications/NvidiaShieldControllerRemap.app                                status window (AppleScript)
#
# Optional environment (needed for a distributable build and for the virtual controller):
#   MACOS_SIGN_IDENTITY        "Developer ID Application: …" (or "Apple Development: …")
#   MACOS_INSTALLER_IDENTITY   "Developer ID Installer: …"   (signs the pkg)
#   MACOS_PROVISIONING_PROFILE provisioning profile for an App ID that Apple approved for the
#                              HID Virtual Device capability (com.apple.developer.hid.virtual.device).
#                              Enables the virtual controller; needs MACOS_SIGN_IDENTITY (same team).
#   MACOS_NOTARY_PROFILE       notarytool keychain profile name (notarize + staple)
set -euo pipefail
[ "$(uname -s)" = Darwin ] || { echo "build-macos-pkg.sh must run on macOS" >&2; exit 1; }
[ $# -eq 3 ] || { echo "usage: $0 <binary> <version> <outdir>" >&2; exit 2; }
BIN="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
VERSION="$2"
OUT="$3"
if [ ! -f "$BIN" ] || [ ! -x "$BIN" ]; then echo "not an executable file: $1" >&2; exit 1; fi
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
M="$ROOT/installers/macos"
# shellcheck source=scripts/lib-macos.sh
. "$ROOT/scripts/lib-macos.sh"
PB=/usr/libexec/PlistBuddy
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
APPDIR="$WORK/root/Library/Application Support/NvidiaShieldControllerRemap"
APP="$APPDIR/NvidiaShieldControllerRemap.app"

# The virtual-controller entitlement is only usable with a provisioning profile that grants it.
KIND=limited
BUNDLE_ID=com.nvidiashieldcontrollerremap.agent
ENT="$M/entitlements-basic.plist"
if [ -n "${MACOS_PROVISIONING_PROFILE:-}" ]; then
  if [ -z "${MACOS_SIGN_IDENTITY:-}" ]; then
    echo "MACOS_PROVISIONING_PROFILE needs MACOS_SIGN_IDENTITY (a certificate from the same team)" >&2
    exit 1
  fi
  security cms -D -i "$MACOS_PROVISIONING_PROFILE" > "$WORK/profile.plist"
  if [ "$($PB -c 'Print :Entitlements:com.apple.developer.hid.virtual.device' "$WORK/profile.plist" 2>/dev/null || true)" != true ]; then
    echo "This provisioning profile does not grant com.apple.developer.hid.virtual.device." >&2
    exit 1
  fi
  TEAM="$($PB -c 'Print :TeamIdentifier:0' "$WORK/profile.plist")"
  APPID="$($PB -c 'Print :Entitlements:com.apple.application-identifier' "$WORK/profile.plist")"
  BUNDLE_ID="${APPID#"$TEAM".}"
  case "$BUNDLE_ID" in
    *'*'*) echo "Use a provisioning profile for an explicit App ID, not a wildcard ($APPID)." >&2; exit 1 ;;
  esac
  cp "$M/entitlements.plist" "$WORK/entitlements.plist"
  $PB -c "Add :com.apple.application-identifier string $APPID" "$WORK/entitlements.plist"
  $PB -c "Add :com.apple.developer.team-identifier string $TEAM" "$WORK/entitlements.plist"
  ENT="$WORK/entitlements.plist"
  KIND=full
  echo "Provisioning profile for $APPID: the virtual controller will be enabled."
else
  echo "NOTE: no provisioning profile, so this build cannot create the virtual controller on macOS."
fi
[ -n "${MACOS_SIGN_IDENTITY:-}" ] || echo "NOTE: ad-hoc signing: fine on this Mac, blocked by Gatekeeper on others."

# Background agent bundle.
install -d "$APP/Contents/MacOS" "$APP/Contents/Resources" "$WORK/root/Library/LaunchAgents" "$WORK/root/Applications"
install -m 755 "$BIN" "$APP/Contents/MacOS/nvidiashieldcontrollerremap"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@BUNDLE_ID@/$BUNDLE_ID/g" "$M/Info.plist" > "$APP/Contents/Info.plist"
cp "$M/art/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
if [ "$KIND" = full ]; then cp "$MACOS_PROVISIONING_PROFILE" "$APP/Contents/embedded.provisionprofile"; fi
install -m 644 "$M/com.nvidiashieldcontrollerremap.agent.plist" "$WORK/root/Library/LaunchAgents/"
install -m 755 "$M/uninstall.sh" "$APPDIR/uninstall.sh"
"$BIN" print-default-config > "$APPDIR/config.toml"
cp "$ROOT/LICENSE" "$ROOT/README.md" "$APPDIR/"
sign_bundle "$APP" "$ENT"

# Status window in /Applications.
make_applet "$M/applets/status.applescript" "$WORK/root/Applications/NvidiaShieldControllerRemap.app" \
  com.nvidiashieldcontrollerremap.status "$VERSION" "$M/art/AppIcon.icns"

# Never let Installer "relocate" a bundle to another copy with the same identifier.
pkgbuild --analyze --root "$WORK/root" "$WORK/components.plist" >/dev/null
n="$($PB -c Print "$WORK/components.plist" | grep -c RootRelativeBundlePath || true)"
i=0
while [ "$i" -lt "$n" ]; do
  $PB -c "Set :$i:BundleIsRelocatable false" "$WORK/components.plist"
  i=$((i + 1))
done

pkgbuild --root "$WORK/root" --component-plist "$WORK/components.plist" \
         --identifier com.nvidiashieldcontrollerremap.pkg --version "$VERSION" \
         --scripts "$M/scripts" --install-location / "$WORK/component.pkg"
install -d "$WORK/resources"
render_variant "$M/resources/welcome.html" "$KIND" "$VERSION" > "$WORK/resources/welcome.html"
render_variant "$M/resources/conclusion.html" "$KIND" "$VERSION" > "$WORK/resources/conclusion.html"
cp "$ROOT/LICENSE" "$WORK/resources/LICENSE.txt"
sed "s/@VERSION@/$VERSION/g" "$M/distribution.xml" > "$WORK/distribution.xml"
mkdir -p "$OUT"
PKG="$OUT/NvidiaShieldControllerRemap-$VERSION-macOS.pkg"
SIGN_ARGS=()
if [ -n "${MACOS_INSTALLER_IDENTITY:-}" ]; then SIGN_ARGS=(--sign "$MACOS_INSTALLER_IDENTITY"); fi
productbuild --distribution "$WORK/distribution.xml" --package-path "$WORK" \
             --resources "$WORK/resources" ${SIGN_ARGS[@]+"${SIGN_ARGS[@]}"} "$PKG"
if [ -n "${MACOS_NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$PKG" --keychain-profile "$MACOS_NOTARY_PROFILE" --wait
  xcrun stapler staple "$PKG"
fi
echo "built $PKG ($KIND build)"
