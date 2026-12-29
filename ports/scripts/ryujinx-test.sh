#!/bin/sh
# Boot the Switch build in Ryujinx with the self test on a virtual SD card,
# then check the picture. macOS; stops only the Ryujinx it started.
#   RYUJINX=/path/to/Ryujinx.app RYUJINX_DATA=/path/to/data ryujinx-test.sh [seconds]
# RYUJINX_DATA is an already set up Ryujinx data folder (it must hold
# system/prod.keys, without which Ryujinx boots nothing). The test adds
# sdcard/switch/fliwheel/ to it.
set -e
ports=$(cd "$(dirname "$0")/.." && pwd)
RYUJINX=${RYUJINX:-/Applications/Ryujinx.app}
D=$ports/testgame/build/ryujinx
bin=$RYUJINX/Contents/MacOS/Ryujinx
app=$ports/switch/build/fliwheel.nro
[ -x "$bin" ] || { echo "set RYUJINX to Ryujinx.app" >&2; exit 1; }
[ -f "$app" ] || { echo "build first: make -C ports/switch" >&2; exit 1; }
[ -f "$RYUJINX_DATA/system/prod.keys" ] || { echo "set RYUJINX_DATA to a set up Ryujinx data folder" >&2; exit 1; }
card=$RYUJINX_DATA/sdcard/switch/fliwheel/games
mkdir -p "$card" "$D/runs"
make -C "$ports/testgame" >/dev/null
cp -R "$ports/testgame/build/games/selftest" "$card/"
echo selftest > "$card/autorun.txt"
swiftc -module-cache-path "$D/swift-cache" "$ports/scripts/window-id.swift" -o "$D/window-id"
out=$(mktemp -d "$D/runs/run.XXXXXX")
"$bin" -r "$RYUJINX_DATA" "$app" > "$out/ryujinx.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null; sleep 3; kill -9 $pid 2>/dev/null || true' EXIT
sleep "${1:-30}"
window=$("$D/window-id" $pid) || { echo "FAIL: no Ryujinx window ($out)"; exit 1; }
screencapture -x -o -l "$window" "$out/window.png"
python3 -I "$ports/scripts/check-frame.py" --window "$out/window.png" || { echo "FAIL: $out/window.png"; exit 1; }
echo "PASS: $out/window.png"
