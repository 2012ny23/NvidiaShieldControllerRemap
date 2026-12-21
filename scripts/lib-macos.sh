# shellcheck shell=bash
# Shared helpers for the macOS build scripts. Sourced, not executed (bash 3.2 compatible).

# render_variant <file> <limited|full> <version>
# Keeps the <!--KIND-->…<!--/KIND--> blocks that match this build, drops the other kind's
# blocks, and fills in @VERSION@. Marker lines must stand on their own line.
render_variant() {
  local file="$1" kind="$2" version="$3" drop=full
  [ "$kind" = full ] && drop=limited
  sed -e "/^<!--$drop-->\$/,/^<!--\/$drop-->\$/d" \
      -e "/^<!--$kind-->\$/d" -e "/^<!--\/$kind-->\$/d" \
      -e "s/@VERSION@/$version/g" "$file"
}

# sign_bundle <bundle> [entitlements.plist]
# Developer ID (hardened runtime, timestamp) when MACOS_SIGN_IDENTITY is set, ad hoc otherwise.
sign_bundle() {
  local bundle="$1" ent="${2:-}"
  local args=()
  if [ -n "$ent" ]; then args=(--entitlements "$ent"); fi
  if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp ${args[@]+"${args[@]}"} --sign "$MACOS_SIGN_IDENTITY" "$bundle"
  else
    codesign --force ${args[@]+"${args[@]}"} --sign - "$bundle"
  fi
  codesign --verify --strict "$bundle"
}

# make_applet <script.applescript> <Out.app> <bundle-id> <version> <icon.icns> [resource ...]
# Compiles an AppleScript into a small app with our icon and identity, then signs it.
make_applet() {
  local src="$1" app="$2" bid="$3" ver="$4" icon="$5"
  shift 5
  rm -rf "$app"
  osacompile -o "$app" "$src"
  local res="$app/Contents/Resources" plist="$app/Contents/Info.plist" r
  cp "$icon" "$res/applet.icns"
  # Newer applet templates carry an asset catalog that would win over applet.icns.
  rm -f "$res/Assets.car"
  plutil -remove CFBundleIconName "$plist" >/dev/null 2>&1 || true
  plutil -replace CFBundleIconFile -string applet "$plist"
  plutil -replace CFBundleIdentifier -string "$bid" "$plist"
  plutil -replace CFBundleShortVersionString -string "$ver" "$plist"
  plutil -replace CFBundleVersion -string "$ver" "$plist"
  plutil -replace NSHumanReadableCopyright -string "NvidiaShieldControllerRemap contributors, MIT License" "$plist"
  for r in "$@"; do cp "$r" "$res/"; done
  sign_bundle "$app"
}
