#!/bin/sh
# Boot the Wii build in a scriptable (Felk) Dolphin with the self test on a
# virtual SD card, save screenshots, and always stop that Dolphin by PID.
#   DOLPHIN_NOGUI=/path/to/dolphin-emu-nogui FLIWHEEL_DOLPHIN_DIR=/scratch/dir \
#       dolphin-test.sh [seconds]
# The dolphin binary needs its Sys folder at Contents/Resources/Sys beside it.
set -e
ports=$(cd "$(dirname "$0")/.." && pwd)
: "${DOLPHIN_NOGUI:?set DOLPHIN_NOGUI to a Felk dolphin-emu-nogui}"
D=${FLIWHEEL_DOLPHIN_DIR:-$ports/testgame/build/dolphin}
card=$D/user/Load/WiiSDSync/apps/fliwheel/games
mkdir -p "$D/user/Config" "$D/shots" "$card"
make -C "$ports/testgame" >/dev/null
cp -R "$ports/testgame/build/games/selftest" "$card/"
echo selftest > "$card/autorun.txt"
if [ ! -f "$D/user/Config/Dolphin.ini" ]; then
    printf '[Core]\nWiiSDCard = True\nWiiSDCardAllowWrites = True\nWiiSDCardEnableFolderSync = True\n[Interface]\nConfirmStop = False\nUsePanicHandlers = False\n[Analytics]\nPermissionAsked = True\nEnabled = False\n' > "$D/user/Config/Dolphin.ini"
    printf '[Options]\nVerbosity = 4\nWriteToConsole = True\nWriteToFile = True\n[Logs]\nOSREPORT = True\nOSREPORT_HLE = True\nBOOT = True\nCOMMON = True\n' > "$D/user/Config/Logger.ini"
fi
FLIWHEEL_SHOTS="$D/shots" "$DOLPHIN_NOGUI" -u "$D/user" -v OGL --script "$ports/scripts/dolphin-shot.py" \
    -e "$ports/wii/build/boot.dol" > "$D/dolphin.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null; sleep 2; kill -9 $pid 2>/dev/null || true' EXIT
sleep "${1:-60}"
grep -o "fliwheel: .*" "$D/dolphin.log" | tail -8
ls "$D/shots"
