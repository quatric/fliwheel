#!/bin/sh
# Boot the Wii build in Dolphin with the self test on a virtual SD card, then
# check the app's log and the picture. Stops only the Dolphin it started.
#   dolphin-test.sh [seconds]
#   FLIWHEEL_JITTEST=1                also compare the recompiler with the
#                                     interpreter on random programs
#   DOLPHIN=/path/to/Dolphin          (default: the macOS app)
#   FLIWHEEL_DOLPHIN_DIR=/scratch/dir (default: ports/testgame/build/dolphin)
set -e
ports=$(cd "$(dirname "$0")/.." && pwd)
DOLPHIN=${DOLPHIN:-/Applications/Dolphin.app/Contents/MacOS/Dolphin}
D=${FLIWHEEL_DOLPHIN_DIR:-$ports/testgame/build/dolphin}
# The app runs its recompiler test when the card asks, so keep that card apart.
[ -z "$FLIWHEEL_JITTEST" ] || D=$D-jit
dol=$ports/wii/build/boot.dol
[ -f "$dol" ] || { echo "build first: make -C ports/wii" >&2; exit 1; }
card=$D/user/Load/WiiSDSync/apps/fliwheel/games
mkdir -p "$D/user/Config" "$D/runs" "$card"
make -C "$ports/testgame" >/dev/null
cp -R "$ports/testgame/build/games/selftest" "$card/"
echo selftest > "$card/autorun.txt"
[ -z "$FLIWHEEL_JITTEST" ] || touch "$card/jittest"
# A new folder for each run, so an old picture never passes for a new one.
out=$(mktemp -d "$D/runs/run.XXXXXX")
printf '[Core]\nWiiSDCard = True\nWiiSDCardAllowWrites = True\nWiiSDCardEnableFolderSync = True\n[Interface]\nUsePanicHandlers = False\nConfirmStop = False\n[Analytics]\nPermissionAsked = True\nEnabled = False\n' > "$D/user/Config/Dolphin.ini"
printf '[Options]\nVerbosity = 4\n[Logs]\nOSREPORT = True\nOSREPORT_HLE = True\n' > "$D/user/Config/Logger.ini"
"$DOLPHIN" -b -u "$D/user" \
    -C Dolphin.General.DumpPath="$out/" -C Dolphin.Core.GFXBackend=OGL \
    -C Dolphin.Movie.DumpFrames=True -C Dolphin.Movie.DumpFramesSilent=True \
    -C GFX.Hacks.EFBToTextureEnable=False \
    -C GFX.Settings.DumpFramesAsImages=True -e "$dol" > "$out/dolphin.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null; sleep 3; kill -9 $pid 2>/dev/null || true' EXIT
sleep "${1:-30}"
sed -n 's/.*fliwheel: /  /p' "$out/dolphin.log" | uniq | tail -8
grep -q "fliwheel: game opened" "$out/dolphin.log" || { echo "FAIL: the game did not open ($out)"; exit 1; }
if [ -n "$FLIWHEEL_JITTEST" ]; then
    grep -q "fliwheel: jit test passed" "$out/dolphin.log" || { grep -a "fliwheel: trial" "$out/dolphin.log"; echo "FAIL: the recompiler test ($out)"; exit 1; }
fi
# The newest complete frame: the last file may still be being written.
frame=$(ls -t "$out"/Frames/*.png 2>/dev/null | sed -n 2p)
[ -n "$frame" ] || { echo "FAIL: Dolphin dumped no frames ($out)"; exit 1; }
python3 -I "$ports/scripts/check-frame.py" "$frame" || { echo "FAIL: $frame"; exit 1; }
echo "PASS: $frame"
