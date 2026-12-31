-- Arguments: directory, command, "left" or "right".
on run argv
	tell application "Ghostty"
		activate
		-- When it has just been launched, Ghostty restores its windows a little later.
		repeat 20 times
			if (count of windows) > 0 then exit repeat
			delay 0.5
		end repeat
		delay 1
		set settings to new surface configuration
		set initial working directory of settings to item 1 of argv
		set initial input of settings to (item 2 of argv) & linefeed
		if (count of windows) is 0 then
			new window with configuration settings
			return
		end if
		set newTab to new tab in front window with configuration settings
		-- The tab is open: failing to move it must not look like a failure.
		try
			if item 3 of argv is "left" then
				set steps to (index of newTab) - 1
				if steps > 0 then perform action ("move_tab:-" & steps) on (focused terminal of newTab)
			end if
		end try
	end tell
end run
