#!/usr/bin/env bash
# Stages the Linux file layout shared by the DEB, RPM, Arch and SteamOS packages.
#   usage: scripts/stage-linux.sh <shieldasxbox-binary> <destdir>
set -euo pipefail
BIN="$1"; DEST="$2"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
C="$ROOT/installers/linux/common"
install -Dm755 "$BIN"                               "$DEST/usr/bin/shieldasxbox"
install -Dm644 "$C/shieldasxbox.service"            "$DEST/usr/lib/systemd/system/shieldasxbox.service"
install -Dm644 "$C/69-shieldasxbox.rules"           "$DEST/usr/lib/udev/rules.d/69-shieldasxbox.rules"
install -Dm644 "$C/99-shieldasxbox-late.rules"      "$DEST/usr/lib/udev/rules.d/99-shieldasxbox-late.rules"
install -Dm644 "$C/modprobe-shieldasxbox.conf"      "$DEST/usr/lib/modprobe.d/shieldasxbox.conf"
install -Dm644 "$C/modules-load-shieldasxbox.conf"  "$DEST/usr/lib/modules-load.d/shieldasxbox.conf"
install -Dm644 "$C/sysusers-shieldasxbox.conf"      "$DEST/usr/lib/sysusers.d/shieldasxbox.conf"
install -d "$DEST/etc/shieldasxbox"
"$BIN" print-default-config > "$DEST/etc/shieldasxbox/config.toml"
chmod 644 "$DEST/etc/shieldasxbox/config.toml"
install -Dm644 "$ROOT/README.md"                    "$DEST/usr/share/doc/shieldasxbox/README.md"
install -Dm644 "$ROOT/LICENSE"                      "$DEST/usr/share/licenses/shieldasxbox/LICENSE"
for f in "$ROOT"/docs/*.md; do install -Dm644 "$f" "$DEST/usr/share/doc/shieldasxbox/$(basename "$f")"; done
