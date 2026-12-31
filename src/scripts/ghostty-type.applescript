-- Arguments: name of the session, text, "active" when someone used the keyboard recently, else "away".
on run argv
	tell application "Ghostty"
		set found to {}
		repeat with x in terminals
			if (name of x) ends with (" " & item 1 of argv) then set end of found to (id of x)
		end repeat
		if (count of found) is not 1 then error "tab not found, or several with this name"
		if (item 3 of argv is "active") and frontmost then
			if (id of focused terminal of selected tab of front window) is (item 1 of found) then error "someone is using this tab"
		end if
		set t to terminal id (item 1 of found)
		input text (item 2 of argv) to t
		delay 1
		send key "enter" to t
	end tell
end run
