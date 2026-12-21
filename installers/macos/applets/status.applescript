-- ShieldAsXbox: shows what the background agent is doing and lets you pause, resume or
-- start it. Compiled into /Applications/ShieldAsXbox.app by scripts/build-macos-pkg.sh.
-- The agent itself runs from /Library/Application Support/ShieldAsXbox (LaunchAgent).

property cliPath : "/Library/Application Support/ShieldAsXbox/ShieldAsXbox.app/Contents/MacOS/shieldasxbox"
property agentPlist : "/Library/LaunchAgents/com.shieldasxbox.agent.plist"
property agentLabel : "com.shieldasxbox.agent"

on run
	set appIcon to path to resource "applet.icns"
	repeat
		set agentUp to true
		try
			set statusText to do shell script quoted form of cliPath & " summary"
		on error
			set agentUp to false
			set statusText to "ShieldAsXbox isn't running." & return & return & "It normally starts by itself when you log in. Click Start to start it now."
		end try
		if not agentUp then
			set actionLabel to "Start"
		else if statusText starts with "ShieldAsXbox is paused" then
			set actionLabel to "Resume"
		else
			set actionLabel to "Pause"
		end if
		set choice to button returned of (display dialog statusText with title "ShieldAsXbox" buttons {"Open Logs", actionLabel, "Done"} default button "Done" with icon appIcon)
		if choice is "Done" then exit repeat
		if choice is "Open Logs" then
			do shell script "mkdir -p \"$HOME/Library/Logs/ShieldAsXbox\" && open \"$HOME/Library/Logs/ShieldAsXbox\""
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
			display dialog errText with title "ShieldAsXbox" buttons {"OK"} default button "OK" with icon caution
		end try
	end repeat
end run
