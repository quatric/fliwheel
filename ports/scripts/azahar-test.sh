#!/bin/sh
# Boot the 3DS build in Azahar with the self test on a virtual SD card, then
# check the picture. macOS; stops only the Azahar it started.
#   AZAHAR=/path/to/Azahar.app azahar-test.sh [seconds]
# Use a portable copy: a `user` folder next to Azahar.app, which is where
# Azahar then keeps its settings and SD card.
set -e
ports=$(cd "$(dirname "$0")/.." && pwd)
AZAHAR=${AZAHAR:-/Applications/Azahar.app}
D=$ports/testgame/build/azahar
app=$ports/n3ds/build/fliwheel.3dsx
bin=$AZAHAR/Contents/MacOS/Azahar
[ -x "$bin" ] || { echo "set AZAHAR to Azahar.app" >&2; exit 1; }
! pgrep -f "^$bin" >/dev/null || { echo "close that Azahar first" >&2; exit 1; }
[ -f "$app" ] || { echo "build first: make -C ports/n3ds" >&2; exit 1; }
user=$(dirname "$AZAHAR")/user
[ -d "$user" ] || { echo "make a portable copy first: mkdir $user" >&2; exit 1; }
card=$user/sdmc/3ds/fliwheel/games
mkdir -p "$card" "$D/runs"
make -C "$ports/testgame" >/dev/null
cp -R "$ports/testgame/build/games/selftest" "$card/"
echo selftest > "$card/autorun.txt"
swiftc -module-cache-path "$D/swift-cache" "$ports/scripts/window-id.swift" -o "$D/window-id"
# A new folder for each run, so an old picture never passes for a new one.
out=$(mktemp -d "$D/runs/run.XXXXXX")
# Azahar stops on a warning dialog if anything but launchd is its parent, so
# start it from a subshell that exits at once.
("$bin" "$app" > "$out/azahar.log" 2>&1 &)
sleep 1
pid=$(pgrep -n -f "^$bin") || { echo "FAIL: Azahar did not start ($out)"; exit 1; }
trap 'kill $pid 2>/dev/null; sleep 3; kill -9 $pid 2>/dev/null || true' EXIT
sleep "${1:-25}"
window=$("$D/window-id" $pid) || { echo "FAIL: no Azahar window ($out)"; exit 1; }
screencapture -x -o -l "$window" "$out/window.png"
python3 -I "$ports/scripts/check-frame.py" --window "$out/window.png" || { echo "FAIL: $out/window.png"; exit 1; }
echo "PASS: $out/window.png"
