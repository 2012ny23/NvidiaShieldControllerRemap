#!/usr/bin/env bash
# Stages the Linux file layout shared by the DEB, RPM, Arch and SteamOS packages.
#   usage: scripts/stage-linux.sh <nvidiashieldcontrollerremap-binary> <destdir>
set -euo pipefail
BIN="$1"; DEST="$2"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
C="$ROOT/installers/linux/common"
install -Dm755 "$BIN"                               "$DEST/usr/bin/nvidiashieldcontrollerremap"
install -Dm644 "$C/nvidiashieldcontrollerremap.service"            "$DEST/usr/lib/systemd/system/nvidiashieldcontrollerremap.service"
install -Dm644 "$C/69-nvidiashieldcontrollerremap.rules"           "$DEST/usr/lib/udev/rules.d/69-nvidiashieldcontrollerremap.rules"
install -Dm644 "$C/99-nvidiashieldcontrollerremap-late.rules"      "$DEST/usr/lib/udev/rules.d/99-nvidiashieldcontrollerremap-late.rules"
install -Dm644 "$C/modprobe-nvidiashieldcontrollerremap.conf"      "$DEST/usr/lib/modprobe.d/nvidiashieldcontrollerremap.conf"
install -Dm644 "$C/modules-load-nvidiashieldcontrollerremap.conf"  "$DEST/usr/lib/modules-load.d/nvidiashieldcontrollerremap.conf"
install -Dm644 "$C/sysusers-nvidiashieldcontrollerremap.conf"      "$DEST/usr/lib/sysusers.d/nvidiashieldcontrollerremap.conf"
install -d "$DEST/etc/nvidiashieldcontrollerremap"
"$BIN" print-default-config > "$DEST/etc/nvidiashieldcontrollerremap/config.toml"
chmod 644 "$DEST/etc/nvidiashieldcontrollerremap/config.toml"
install -Dm644 "$ROOT/README.md"                    "$DEST/usr/share/doc/nvidiashieldcontrollerremap/README.md"
install -Dm644 "$ROOT/LICENSE"                      "$DEST/usr/share/licenses/nvidiashieldcontrollerremap/LICENSE"
for f in "$ROOT"/docs/*.md; do install -Dm644 "$f" "$DEST/usr/share/doc/nvidiashieldcontrollerremap/$(basename "$f")"; done
