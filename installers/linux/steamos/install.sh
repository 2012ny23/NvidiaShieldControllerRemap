#!/usr/bin/env bash
# ShieldAsXbox installer for SteamOS and any other systemd-based Linux without a package.
#
# SteamOS keeps /usr read-only and replaces it on every OS update, so this installer puts
# everything in locations that persist across updates:
#   binary  -> /var/lib/shieldasxbox/bin/shieldasxbox
#   unit    -> /etc/systemd/system/shieldasxbox.service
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
PREFIX=/var/lib/shieldasxbox
BIN="$PREFIX/bin/shieldasxbox"

if [ "$(id -u)" -ne 0 ]; then
  echo "Please run with sudo: sudo $0 $*" >&2
  exit 1
fi

uninstall() {
  echo "Removing ShieldAsXbox..."
  systemctl disable --now shieldasxbox.service 2>/dev/null || true   # restores controller access
  rm -f /etc/systemd/system/shieldasxbox.service \
        /etc/udev/rules.d/69-shieldasxbox.rules \
        /etc/udev/rules.d/99-shieldasxbox-late.rules \
        /etc/modprobe.d/shieldasxbox.conf \
        /etc/modules-load.d/shieldasxbox.conf \
        /etc/sysusers.d/shieldasxbox.conf
  systemctl daemon-reload || true
  udevadm control --reload-rules || true
  udevadm trigger --action=change --subsystem-match=hidraw --subsystem-match=input || true
  setfacl -x u:shieldasxbox /dev/uinput 2>/dev/null || true
  rm -rf "$PREFIX" /var/log/shieldasxbox
  echo "Configuration kept in /etc/shieldasxbox (delete it manually if you wish)."
  echo "Done."
}

if [ "${1:-}" = "--uninstall" ]; then
  uninstall
  exit 0
fi

SRC_BIN="$HERE/shieldasxbox"
[ -x "$SRC_BIN" ] || { echo "shieldasxbox binary not found next to install.sh" >&2; exit 1; }
COMMON="$HERE/common"
[ -d "$COMMON" ] || { echo "missing 'common' folder with service/udev files" >&2; exit 1; }

echo "Installing ShieldAsXbox to $PREFIX ..."
systemctl stop shieldasxbox.service 2>/dev/null || true
install -Dm755 "$SRC_BIN" "$BIN"
sed "s#/usr/bin/shieldasxbox#$BIN#g" "$COMMON/shieldasxbox.service" > /etc/systemd/system/shieldasxbox.service
chmod 644 /etc/systemd/system/shieldasxbox.service
install -Dm644 "$COMMON/69-shieldasxbox.rules" /etc/udev/rules.d/69-shieldasxbox.rules
install -Dm644 "$COMMON/99-shieldasxbox-late.rules" /etc/udev/rules.d/99-shieldasxbox-late.rules
install -Dm644 "$COMMON/modprobe-shieldasxbox.conf" /etc/modprobe.d/shieldasxbox.conf
install -Dm644 "$COMMON/modules-load-shieldasxbox.conf" /etc/modules-load.d/shieldasxbox.conf
install -Dm644 "$COMMON/sysusers-shieldasxbox.conf" /etc/sysusers.d/shieldasxbox.conf
if [ ! -f /etc/shieldasxbox/config.toml ]; then
  install -d /etc/shieldasxbox
  "$BIN" print-default-config > /etc/shieldasxbox/config.toml
fi

systemd-sysusers /etc/sysusers.d/shieldasxbox.conf
modprobe uinput 2>/dev/null || true
udevadm control --reload-rules
systemctl daemon-reload
systemctl enable --now shieldasxbox.service

echo
"$BIN" version
echo "ShieldAsXbox is installed and running. Connect your SHIELD controller."
echo "Check with:  $BIN status"
echo "If a SteamOS update ever removes it, run this installer again."
