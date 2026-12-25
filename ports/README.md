# Console ports

The Rust emulator core (`core/`) is cross-compiled, with `std`, into a static
library (`ffi/`, C API in `include/fliwheel.h`). Each console adds a small C
frontend over the shared app in `common/`.

| Console | Build | Output | Run on the console or an emulator |
| --- | --- | --- | --- |
| Wii | `make -C ports/wii` | `boot.dol` (`sd:/apps/fliwheel/`) | self test passes in Dolphin |
| Wii U (Aroma) | `make -C ports/wiiu` | `fliwheel.wuhb` | not yet |
| 3DS | `make -C ports/n3ds` | `fliwheel.3dsx` | not yet |
| Switch | `make -C ports/switch` | `fliwheel.nro` | not yet |
| DS | not ported | | |

Game bundle folders go in `games/` under the app's folder:
`sd:/apps/fliwheel/` (Wii), `sd:/wiiu/apps/fliwheel/` (Wii U),
`sd:/3ds/fliwheel/` (3DS), `sd:/switch/fliwheel/` (Switch).

## Building

    git submodule update --init
    ports/scripts/setup-std.sh
    make -C ports/wii

This needs devkitPro (libogc2 for the Wii) and nightly Rust. Set
`FLIWHEEL_CACHE` to keep the toolchain and build output somewhere else.

`std` is built from source with `libc` patched by `scripts/setup-std.sh`;
`targets/` holds the Wii/Wii U and Switch target descriptions (the 3DS one is
built into Rust).

## Testing

`make -C ports/testgame check` runs a small original ARM program through the C
API on the build machine.

`sh ports/scripts/dolphin-test.sh` boots the Wii build in Dolphin with that
program, waits for the app to log that it opened it, and checks the colour bars
in a dumped frame. With `FLIWHEEL_JITTEST=1` it first runs 20,000 random ARM
and Thumb programs through both the recompiler and the interpreter and
compares registers, flags and memory.

To see where the Wii build spends its time, build it with `make PROFILE=1 -B`,
run the test above for 40 seconds or more, then
`python3 ports/scripts/profile.py <run folder>/dolphin.log ports/wii/build/fliwheel.elf`.
Rebuild without `PROFILE` afterwards.

The Felk (scriptable) Dolphin builds tried so far hang inside libogc2's
`SYS_Init`, before `main`, even for an empty libogc2 program; stock Dolphin
does not. `scripts/dolphin-shot.py` is the script for a Felk build that does
boot.

## Limits

* **DS:** this core does not fit. The DS has 4 MB of RAM, the game heap alone
  may grow to 64 MB, the program is about 2 MB, and Rust has no `std` there.
* **Speed:** too slow to play so far. In Dolphin, the retail games tried on the
  Wii build (Tetris, both Pac-Mans, Vortex, Zuma, Sonic, Mini Golf) draw
  correctly at roughly 4 to 12 frames a second. The time goes mostly into the
  software renderer behind the runtime's graphics calls, not into running the
  game's code, which is recompiled to PowerPC (about 11 million guest
  instructions a second on the self test, against 55 million on a desktop).
  Real hardware is unmeasured; the other consoles interpret.
* **Self-modifying code:** the recompiler notices stores made by translated
  code into translated code, not ones made by the interpreter or by file
  loads. Code overwritten that way would run stale.
* **Audio:** WAV only; `.m4a` and `.mp3` music is silent.
* The self updaters look at `quatric/fliwheel` releases.
