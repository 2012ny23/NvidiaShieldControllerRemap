-- NvidiaShieldControllerRemap: shows what the background agent is doing and lets you pause, resume or
-- start it. Compiled into /Applications/NvidiaShieldControllerRemap.app by scripts/build-macos-pkg.sh.
-- The agent itself runs from /Library/Application Support/NvidiaShieldControllerRemap (LaunchAgent).

property cliPath : "/Library/Application Support/NvidiaShieldControllerRemap/NvidiaShieldControllerRemap.app/Contents/MacOS/nvidiashieldcontrollerremap"
property agentPlist : "/Library/LaunchAgents/com.nvidiashieldcontrollerremap.agent.plist"
property agentLabel : "com.nvidiashieldcontrollerremap.agent"

on run
	set appIcon to path to resource "applet.icns"
	repeat
		set agentUp to true
		try
			set statusText to do shell script quoted form of cliPath & " summary"
		on error
			set agentUp to false
			set statusText to "NvidiaShieldControllerRemap isn't running." & return & return & "It normally starts by itself when you log in. Click Start to start it now."
		end try
		if not agentUp then
			set actionLabel to "Start"
		else if statusText starts with "NvidiaShieldControllerRemap is paused" then
			set actionLabel to "Resume"
		else
			set actionLabel to "Pause"
		end if
		set choice to button returned of (display dialog statusText with title "NvidiaShieldControllerRemap" buttons {"Open Logs", actionLabel, "Done"} default button "Done" with icon appIcon)
		if choice is "Done" then exit repeat
		if choice is "Open Logs" then
			do shell script "mkdir -p \"$HOME/Library/Logs/NvidiaShieldControllerRemap\" && open \"$HOME/Library/Logs/NvidiaShieldControllerRemap\""
			exit repeat
		end if
		try
			if choice is "Start" then
				do shell script "launchctl bootstrap gui/$(id -u) " & quoted form of agentPlist & " 2>/dev/null || launchctl kickstart gui/$(id -u)/" & agentLabel
				delay 1.5
			else if choice is "Pause" then
				do shell script quoted form of cliPath & " pause"
				delay 0.5
			else
				do shell script quoted form of cliPath & " resume"
				delay 0.5
			end if
		on error errText
			display dialog errText with title "NvidiaShieldControllerRemap" buttons {"OK"} default button "OK" with icon caution
		end try
	end repeat
end run
