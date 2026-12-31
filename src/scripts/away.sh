# The part of `imback on` and `imback off` that needs an administrator. Run by sudo, with "on" or "off".
# "on" reads the address of the heartbeat, on one line, then what fdesetup wants, or nothing.
set -u
PATH=/usr/bin:/bin:/usr/sbin:/sbin
ROOT=
label=io.github.rayanhanader.imback.away
folder="$ROOT/Library/Application Support/imback"
plist="$ROOT/Library/LaunchDaemons/$label.plist"
updates="$ROOT/Library/Preferences/com.apple.SoftwareUpdate"
keys="AutomaticallyInstallMacOSUpdates CriticalUpdateInstall ConfigDataInstall AutomaticDownload"
failed=0
umask 022
launchctl bootout "system/$label" 2>/dev/null

if [ "$1" = off ]; then
  if [ -f "$folder/updates" ]; then
    while read -r key value; do
      case "$value" in
        1) defaults write "$updates" "$key" -bool true ;;
        0) defaults write "$updates" "$key" -bool false ;;
        *) defaults delete "$updates" "$key" 2>/dev/null || true ;;
      esac || failed=1
    done < "$folder/updates"
  fi
  [ "$failed" = 0 ] && rm -f "$plist" "$folder/updates" "$folder/heartbeat" "$folder/watch.sh" && rmdir "$folder" 2>/dev/null
  exit $failed
fi

mkdir -p "$folder" || exit 1
# What to put back later. Not when it is already on: that would remember our own changes.
if [ ! -f "$folder/updates" ]; then
  for key in $keys; do echo "$key $(defaults read "$updates" "$key" 2>/dev/null || echo -)"; done > "$folder/updates.new"
  mv "$folder/updates.new" "$folder/updates" || exit 1
fi
for key in $keys; do defaults write "$updates" "$key" -bool false || { echo "updates: $key was not changed"; failed=1; }; done

IFS= read -r address
if [ -n "$address" ]; then
  (umask 077; printf '%s\n' "$address" > "$folder/heartbeat")
  cat > "$folder/watch.sh" <<'WATCH'
#!/bin/bash
# Installed by `imback on`. macOS runs it every minute, even at the login window. It tells the heartbeat service that all
# is well, or that the Mac waits for a password.
PATH=/usr/bin:/bin:/usr/sbin:/sbin
STATE=/var/run/imback-away   # emptied by macOS at each start
address=$(cat "$(dirname "$0")/heartbeat") || exit 0
now=$(date +%s)
mkdir -p "$STATE"
get() { cat "$STATE/$1" 2>/dev/null || echo 0; }
call() { printf 'url = "%s"\n' "$1" | curl -fsS -m 20 --retry 2 -A imback -o /dev/null -K -; }
if [ "$(stat -f %Su /dev/console)" = root ]; then
  [ -f "$STATE/waiting" ] || echo "$now" > "$STATE/waiting"
  [ $((now - $(get waiting))) -ge 50 ] && [ ! -f "$STATE/told" ] && call "$address/fail" && touch "$STATE/told"
else
  if [ -f "$STATE/waiting" ]; then rm -f "$STATE/waiting" "$STATE/told" "$STATE/called"; fi
  [ $((now - $(get called))) -ge 290 ] && call "$address" && echo "$now" > "$STATE/called"
fi
exit 0
WATCH
  cat > "$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>$label</string>
	<key>ProgramArguments</key>
	<array>
		<string>/bin/bash</string>
		<string>$folder/watch.sh</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>StartInterval</key>
	<integer>60</integer>
</dict>
</plist>
PLIST
  started=0
  for _ in 1 2 3 4 5 6; do launchctl bootstrap system "$plist" 2>/dev/null && started=1 && break; sleep 0.5; done
  [ "$started" = 1 ] || { echo "heartbeat: macOS did not accept it"; failed=1; }
fi

credentials=$(cat)
if [ -n "$credentials" ]; then
  if printf '%s' "$credentials" | fdesetup authrestart -inputplist -delayminutes -1 >/dev/null 2>&1; then
    echo "prepared"
  else
    echo "FileVault: it could not be prepared"; failed=1
  fi
fi
exit $failed
