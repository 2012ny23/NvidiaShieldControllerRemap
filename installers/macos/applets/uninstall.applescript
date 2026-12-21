-- Uninstall NvidiaShieldControllerRemap. Compiled by scripts/build-macos-dmg.sh; the removal itself is
-- uninstall.sh (installers/macos/uninstall.sh), bundled in this app's Resources folder.

on run
	set appIcon to path to resource "applet.icns"
	display dialog "Remove NvidiaShieldControllerRemap from this Mac?" & return & return & "Your SHIELD controller is released right away. Settings and logs in your Library folder are kept." with title "Uninstall NvidiaShieldControllerRemap" buttons {"Cancel", "Uninstall"} default button "Uninstall" cancel button "Cancel" with icon appIcon
	set removerPath to POSIX path of (path to resource "uninstall.sh")
	try
		do shell script "/bin/sh " & quoted form of removerPath with prompt "NvidiaShieldControllerRemap needs your password to remove itself." with administrator privileges
	on error errText number errNum
		if errNum is -128 then return
		display dialog "NvidiaShieldControllerRemap could not be removed:" & return & return & errText with title "Uninstall NvidiaShieldControllerRemap" buttons {"OK"} default button "OK" with icon stop
		return
	end try
	display dialog "NvidiaShieldControllerRemap has been removed." with title "Uninstall NvidiaShieldControllerRemap" buttons {"OK"} default button "OK" with icon appIcon
end run
