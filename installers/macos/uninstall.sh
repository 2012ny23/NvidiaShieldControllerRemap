#!/bin/sh
# ShieldAsXbox uninstaller for macOS. Used by "Uninstall ShieldAsXbox" in the disk image, or:
#   sudo sh "/Library/Application Support/ShieldAsXbox/uninstall.sh"
if [ "$(id -u)" -ne 0 ]; then echo "Run with sudo." >&2; exit 1; fi
for uid in $(ps -axo uid=,comm= | awk '/loginwindow/ {print $1}' | sort -u); do
    launchctl bootout "gui/$uid/com.shieldasxbox.agent" 2>/dev/null || true
done
rm -f /Library/LaunchAgents/com.shieldasxbox.agent.plist
# Only remove the command-line link if it is ours.
case "$(readlink /usr/local/bin/shieldasxbox 2>/dev/null)" in
    *"/ShieldAsXbox/ShieldAsXbox.app/"*) rm -f /usr/local/bin/shieldasxbox ;;
esac
rm -rf "/Library/Application Support/ShieldAsXbox" "/Applications/ShieldAsXbox.app"
pkgutil --forget com.shieldasxbox.pkg >/dev/null 2>&1 || true
echo "ShieldAsXbox removed. Per-user logs/settings remain in ~/Library/Logs/ShieldAsXbox and"
# shellcheck disable=SC2088 # literal text for the user
echo "~/Library/Application Support/ShieldAsXbox (safe to delete)."
