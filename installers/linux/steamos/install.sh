#!/usr/bin/env bash
# NvidiaShieldControllerRemap installer for SteamOS and any other systemd-based Linux without a package.
#
# SteamOS keeps /usr read-only and replaces it on every OS update, so this installer puts
# everything in /var and /etc (an update may still reset /etc; run this again if so):
#   binary  -> /var/lib/nvidiashieldcontrollerremap/bin/nvidiashieldcontrollerremap
#   unit    -> /etc/systemd/system/nvidiashieldcontrollerremap.service
#   rules   -> /etc/udev/rules.d, /etc/modprobe.d, /etc/modules-load.d, /etc/sysusers.d
# It never disables SteamOS's read-only root (steamos-readonly).
#
# Usage (Desktop Mode → Konsole, from the extracted release folder):
#   sudo ./install.sh            install or update
#   sudo ./install.sh --uninstall
#
# On SteamOS, `sudo` needs a password for the "deck" user: set one once with `passwd`.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
PREFIX=/var/lib/nvidiashieldcontrollerremap
BIN="$PREFIX/bin/nvidiashieldcontrollerremap"

if [ "$(id -u)" -ne 0 ]; then
  echo "Please run with sudo: sudo $0 $*" >&2
  exit 1
fi

uninstall() {
  echo "Removing NvidiaShieldControllerRemap..."
  systemctl disable --now nvidiashieldcontrollerremap.service 2>/dev/null || true   # restores controller access
  rm -f /etc/systemd/system/nvidiashieldcontrollerremap.service \
        /etc/udev/rules.d/69-nvidiashieldcontrollerremap.rules \
        /etc/udev/rules.d/99-nvidiashieldcontrollerremap-late.rules \
        /etc/modprobe.d/nvidiashieldcontrollerremap.conf \
        /etc/modules-load.d/nvidiashieldcontrollerremap.conf \
        /etc/sysusers.d/nvidiashieldcontrollerremap.conf
  systemctl daemon-reload || true
  udevadm control --reload-rules || true
  udevadm trigger --action=change --subsystem-match=hidraw --subsystem-match=input || true
  setfacl -x u:nvidiashieldcontrollerremap /dev/uinput 2>/dev/null || true
  rm -rf "$PREFIX" /var/log/nvidiashieldcontrollerremap
  echo "Configuration kept in /etc/nvidiashieldcontrollerremap (delete it manually if you wish)."
  echo "Done."
}

if [ "${1:-}" = "--uninstall" ]; then
  uninstall
  exit 0
fi

[ -d /run/systemd/system ] || { echo "This system does not run systemd, which this program needs." >&2; exit 1; }

SRC_BIN="$HERE/nvidiashieldcontrollerremap"
[ -x "$SRC_BIN" ] || { echo "nvidiashieldcontrollerremap binary not found next to install.sh" >&2; exit 1; }
COMMON="$HERE/common"
[ -d "$COMMON" ] || { echo "missing 'common' folder with service/udev files" >&2; exit 1; }

echo "Installing NvidiaShieldControllerRemap to $PREFIX ..."
systemctl stop nvidiashieldcontrollerremap.service 2>/dev/null || true
install -Dm755 "$SRC_BIN" "$BIN"
sed "s#/usr/bin/nvidiashieldcontrollerremap#$BIN#g" "$COMMON/nvidiashieldcontrollerremap.service" > /etc/systemd/system/nvidiashieldcontrollerremap.service
chmod 644 /etc/systemd/system/nvidiashieldcontrollerremap.service
install -Dm644 "$COMMON/69-nvidiashieldcontrollerremap.rules" /etc/udev/rules.d/69-nvidiashieldcontrollerremap.rules
install -Dm644 "$COMMON/99-nvidiashieldcontrollerremap-late.rules" /etc/udev/rules.d/99-nvidiashieldcontrollerremap-late.rules
install -Dm644 "$COMMON/modprobe-nvidiashieldcontrollerremap.conf" /etc/modprobe.d/nvidiashieldcontrollerremap.conf
install -Dm644 "$COMMON/modules-load-nvidiashieldcontrollerremap.conf" /etc/modules-load.d/nvidiashieldcontrollerremap.conf
install -Dm644 "$COMMON/sysusers-nvidiashieldcontrollerremap.conf" /etc/sysusers.d/nvidiashieldcontrollerremap.conf
if [ ! -f /etc/nvidiashieldcontrollerremap/config.toml ]; then
  install -d /etc/nvidiashieldcontrollerremap
  "$BIN" print-default-config > /etc/nvidiashieldcontrollerremap/config.toml
fi

systemd-sysusers /etc/sysusers.d/nvidiashieldcontrollerremap.conf
modprobe uinput 2>/dev/null || true
udevadm control --reload-rules
systemctl daemon-reload
systemctl enable --now nvidiashieldcontrollerremap.service

echo
"$BIN" version
echo "NvidiaShieldControllerRemap is installed and running. Connect your SHIELD controller."
echo "Check with:  sudo $BIN summary"
echo "If a SteamOS update ever removes it, run this installer again."
