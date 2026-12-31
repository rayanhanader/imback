-- Arguments: name of the session, text, "active" when someone used the keyboard recently, else "away".
on run argv
	tell application "Terminal"
		set found to {}
		repeat with w in windows
			repeat with t in tabs of w
				-- The name of a window only speaks of its selected tab.
				try
					if (custom title of t) ends with (" " & item 1 of argv) or (t is selected and (name of w) contains (" " & (item 1 of argv) & " ")) then set end of found to {w, t}
				end try
			end repeat
		end repeat
		if (count of found) is not 1 then error "window not found, or several with this name"
		set {w, t} to item 1 of found
		if (item 3 of argv is "active") and frontmost and (index of w is 1) then error "someone is using this window"
		do script (item 2 of argv) in t
	end tell
end run
