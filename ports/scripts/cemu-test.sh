#!/bin/sh
# Boot the Wii U build in Cemu with the self test on its virtual SD card, then
# check that the app's log says the game opened. macOS; stops only the Cemu it
# started.
#   CEMU=/path/to/Cemu.app cemu-test.sh [seconds]
# No picture check: Cemu 2.6 shows the app's screen as black (the GPU clear
# reaches the window, the copy from the CPU's surface does not).
set -e
ports=$(cd "$(dirname "$0")/.." && pwd)
CEMU=${CEMU:-/Applications/Cemu.app}
bin=$CEMU/Contents/MacOS/Cemu
app=$ports/wiiu/build/fliwheel.wuhb
data="$HOME/Library/Application Support/Cemu"
[ -x "$bin" ] || { echo "set CEMU to Cemu.app" >&2; exit 1; }
[ -f "$app" ] || { echo "build first: make -C ports/wiiu" >&2; exit 1; }
[ -f "$data/settings.xml" ] || { echo "start Cemu once first" >&2; exit 1; }
! pgrep -f "^$bin" >/dev/null || { echo "close that Cemu first" >&2; exit 1; }
! grep -q '<logflag>' "$data/settings.xml" || { echo "remove <logflag> from Cemu's settings.xml" >&2; exit 1; }
card=$data/sdcard/wiiu/apps/fliwheel/games
mkdir -p "$card" "$ports/testgame/build/cemu"
make -C "$ports/testgame" >/dev/null
cp -R "$ports/testgame/build/games/selftest" "$card/"
echo selftest > "$card/autorun.txt"
out=$(mktemp -d "$ports/testgame/build/cemu/run.XXXXXX")
# The app's log lines only reach Cemu's log with logging on. Put the settings
# back however the script ends.
cp "$data/settings.xml" "$out/settings.xml.before"
pid=
trap 'if [ -n "$pid" ]; then kill $pid 2>/dev/null; sleep 3; kill -9 $pid 2>/dev/null || true; fi; cp "$out/settings.xml.before" "$data/settings.xml"' EXIT
sed -i '' 's|<content>|<content><logflag>18446744073709551615</logflag>|' "$data/settings.xml"
rm -f "$data/log.txt"
"$bin" -g "$app" > "$out/cemu.out" 2>&1 &
pid=$!
sleep "${1:-25}"
grep -a 'OSConsole\] fliwheel: ' "$data/log.txt" | sed 's/.*fliwheel: /  /' | tail -8
grep -aq 'OSConsole\] fliwheel: game opened' "$data/log.txt" || { echo "FAIL: the game did not open ($out)"; exit 1; }
echo "PASS: the game opened ($out)"
