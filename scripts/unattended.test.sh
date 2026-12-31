#!/bin/bash
# Tries the guard of unattended.sh with stand-ins: this Mac never restarts.
set -u
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT; mkdir "$dir/bin"; failed=0
"$(dirname "$0")/unattended.sh" guard | sed "s#^PATH=.*#PATH=$dir/bin:/usr/bin:/bin:/usr/sbin:/sbin#" > "$dir/guard"
export F="$dir" T_SINCE="$dir/since" T_LAST="$dir/last" T_LOG="$dir/log"
printf '#!/bin/bash\ncat "$F/console"\n' > "$dir/bin/stat"
printf '#!/bin/bash\ncat "$F/auto" 2>/dev/null\n' > "$dir/bin/defaults"
printf '#!/bin/bash\necho "{ sec = $(cat "$F/boot"), usec = 1 } Thu"\n' > "$dir/bin/sysctl"
printf '#!/bin/bash\n[ "$1" = +%%s ] && cat "$F/now" || echo today\n' > "$dir/bin/date"
printf '#!/bin/bash\necho "$*" >> "$F/restarts"\n' > "$dir/bin/shutdown"
chmod +x "$dir"/bin/*
at() { echo "$1" > "$dir/now"; bash "$dir/guard"; }
reset() { rm -f "$dir"/{since,last,log,restarts}; echo root > "$dir/console"; echo me > "$dir/auto"; echo 100000 > "$dir/boot"; }
is() { local n; n=$(cat "$dir/restarts" 2>/dev/null | wc -l | tr -d ' '); [ "$n" = "$2" ] && echo "ok    $1" || { echo "FAIL  $1: $n restarts"; failed=1; }; }

reset; echo me > "$dir/console"; at 101000; at 102000; is "someone is logged in" 0
reset; at 101000; at 101179; is "not before 3 minutes" 0; at 101180; is "after 3 minutes" 1
grep -q -- "-r now" "$dir/restarts" && echo "ok    it is a restart" || failed=1
reset; at 101000; echo me > "$dir/console"; at 101100; echo root > "$dir/console"; at 101200; is "a login starts the count again" 0
reset; rm "$dir/auto"; at 101000; at 102000; is "automatic login is off" 0
reset; at 100010; at 100299; is "still starting" 0
reset; at 101000; at 101200; rm "$dir/since"; echo 101210 > "$dir/boot"; at 101600; at 101900; is "never in a loop" 1; at 104900; is "again after an hour" 2
exit $failed
