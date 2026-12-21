#!/bin/sh
# NvidiaShieldControllerRemap uninstaller for macOS. Used by "Uninstall NvidiaShieldControllerRemap" in the disk image, or:
#   sudo sh "/Library/Application Support/NvidiaShieldControllerRemap/uninstall.sh"
if [ "$(id -u)" -ne 0 ]; then echo "Run with sudo." >&2; exit 1; fi
for uid in $(ps -axo uid=,comm= | awk '/loginwindow/ {print $1}' | sort -u); do
    launchctl bootout "gui/$uid/com.nvidiashieldcontrollerremap.agent" 2>/dev/null || true
done
rm -f /Library/LaunchAgents/com.nvidiashieldcontrollerremap.agent.plist
# Only remove the command-line link if it is ours.
case "$(readlink /usr/local/bin/nvidiashieldcontrollerremap 2>/dev/null)" in
    *"/NvidiaShieldControllerRemap/NvidiaShieldControllerRemap.app/"*) rm -f /usr/local/bin/nvidiashieldcontrollerremap ;;
esac
rm -rf "/Library/Application Support/NvidiaShieldControllerRemap" "/Applications/NvidiaShieldControllerRemap.app"
pkgutil --forget com.nvidiashieldcontrollerremap.pkg >/dev/null 2>&1 || true
echo "NvidiaShieldControllerRemap removed. Per-user logs/settings remain in ~/Library/Logs/NvidiaShieldControllerRemap and"
# shellcheck disable=SC2088 # literal text for the user
echo "~/Library/Application Support/NvidiaShieldControllerRemap (safe to delete)."
