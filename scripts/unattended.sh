#!/bin/bash
# For a Mac left alone, with automatic login on. When the display of macOS crashes, the Mac goes back to the login window
# without restarting, and automatic login only works after a restart. This restarts it when nobody logs in for 3 minutes.
#   sudo scripts/unattended.sh on      before you leave
#   sudo scripts/unattended.sh off     when you are back
set -euo pipefail
label=io.github.rayanhanader.imback.unattended
folder="/Library/Application Support/imback"
plist="/Library/LaunchDaemons/$label.plist"

guard() {
  cat <<'GUARD'
#!/bin/bash
# Installed by imback, scripts/unattended.sh. macOS runs it every 30 seconds, as root.
PATH=/usr/bin:/bin:/usr/sbin:/sbin
since=${T_SINCE:-/var/run/imback-login-window}      # emptied by macOS at each start
last=${T_LAST:-/var/db/imback-last-restart}
log=${T_LOG:-/var/log/imback-unattended.log}
now=$(date +%s)
started=$(sysctl -n kern.boottime | sed 's/^{ sec = \([0-9]*\),.*/\1/')
[ "$(stat -f %Su /dev/console)" = root ] || { rm -f "$since"; exit 0; }        # someone is logged in
[ -n "$(defaults read /Library/Preferences/com.apple.loginwindow autoLoginUser 2>/dev/null)" ] || exit 0
[ $((now - started)) -ge 300 ] || exit 0                                       # still starting
[ -s "$since" ] || echo "$now" > "$since"
[ $((now - $(cat "$since"))) -ge 180 ] || exit 0
[ $((now - $(cat "$last" 2>/dev/null || echo 0))) -ge 3600 ] || exit 0         # never in a loop
echo "$now" > "$last" || exit 1
echo "$(date '+%F %T') nobody logged in for 3 minutes: restarting" >> "$log"
shutdown -r now
GUARD
}

case "${1:-}" in
  guard) guard; exit ;;
  on | off) [ "$(id -u)" = 0 ] || { echo "Run it with sudo." >&2; exit 1; } ;;
  *) echo "Usage: sudo $0 on | off" >&2; exit 2 ;;
esac
launchctl bootout "system/$label" 2>/dev/null || true
if [ "$1" = off ]; then
  rm -f "$plist" "$folder/unattended.sh"
  rmdir "$folder" 2>/dev/null || true
  echo "Off: this Mac stays at the login window."
  exit
fi
if [ -z "$(defaults read /Library/Preferences/com.apple.loginwindow autoLoginUser 2>/dev/null)" ]; then
  echo "Automatic login is off: a restart would not help. Turn it on first." >&2
  exit 1
fi
# Only root may change what root runs.
install -d -o root -g wheel -m 755 "$folder"
guard > "$folder/unattended.sh.new"
chown root:wheel "$folder/unattended.sh.new"; chmod 755 "$folder/unattended.sh.new"
mv -f "$folder/unattended.sh.new" "$folder/unattended.sh"
cat > "$plist" <<E2
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>$label</string>
	<key>ProgramArguments</key>
	<array>
		<string>/bin/bash</string>
		<string>$folder/unattended.sh</string>
	</array>
	<key>StartInterval</key>
	<integer>30</integer>
	<key>RunAtLoad</key>
	<true/>
</dict>
</plist>
E2
chown root:wheel "$plist"; chmod 644 "$plist"
for _ in 1 2 3 4 5 6; do launchctl bootstrap system "$plist" 2>/dev/null && ok=1 && break; sleep 0.5; done
[ "${ok:-}" = 1 ] || { echo "macOS did not accept the service." >&2; exit 1; }
echo "On: if nobody is logged in for 3 minutes, this Mac restarts, once an hour at most."
