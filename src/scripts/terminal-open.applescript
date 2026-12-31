-- Arguments: directory, command, "left" or "right" (Terminal opens windows: ignored).
on run argv
	tell application "Terminal"
		activate
		do script "cd " & quoted form of (item 1 of argv) & " && " & (item 2 of argv)
	end tell
end run
