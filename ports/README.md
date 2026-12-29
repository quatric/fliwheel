# Console ports

The Rust emulator core (`core/`) is cross-compiled, with `std`, into a static
library (`ffi/`, C API in `include/fliwheel.h`). Each console adds a small C
frontend over the shared app in `common/`.

| Console | Build | Output | Run on the console or an emulator |
| --- | --- | --- | --- |
| Wii | `make -C ports/wii` | `boot.dol` (`sd:/apps/fliwheel/`) | self test passes in Dolphin |
| Wii U (Aroma) | `make -C ports/wiiu` | `fliwheel.wuhb` | self test and four games open in Cemu, picture black there |
| 3DS | `make -C ports/n3ds` | `fliwheel.3dsx` | self test passes in Azahar, four games draw |
| Switch | `make -C ports/switch` | `fliwheel.nro` | self test passes in Ryujinx, four games reach their menus |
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

The other consoles have the same kind of script, for macOS. Each takes the
emulator from a variable and stops only the copy it started:

    CEMU=/path/to/Cemu.app sh ports/scripts/cemu-test.sh
    RYUJINX=/path/to/Ryujinx.app RYUJINX_DATA=/path/to/data sh ports/scripts/ryujinx-test.sh
    AZAHAR=/path/to/Azahar.app sh ports/scripts/azahar-test.sh

`cemu-test.sh` only checks the app's log: Cemu 2.6 shows the Wii U build's
screen as black (a GPU clear reaches the window, the copy from the CPU-written
surface does not). `azahar-test.sh` needs a portable copy of Azahar (a `user`
folder beside the app).

Tetris, Ms. PAC-MAN, Sudoku and Sonic were each tried on the 3DS, Switch and
Wii U builds for about a minute, without input. On Switch all four reached a
menu or name screen. On 3DS in Azahar all four draw correctly but slowly,
about 1 to 4 frames a second. On Wii U all four open; Cemu's logging, needed
to see that, slows it too much to say how fast. Nothing has run on real
hardware.

The 3DS build writes its log, including why it stopped, to
`sd:/3ds/fliwheel/log.txt`.

The PowerPC target turns off LLVM's `crbits`: with it, `std` uses `crnand`,
on which the Wii U build stopped for good in Cemu 2.6 (in
`Path::file_name`, while opening a game).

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
* **Speed:** the Wii build recompiles game code to PowerPC and draws the
  runtime's graphics calls with GX (`make GPU=0` keeps the software renderer).
  In Dolphin, the title and menu screens of the games tried draw at about 20 to
  80 frames a second; gameplay and real hardware are unmeasured. The other
  consoles interpret and draw in software, which is far slower.
* **Graphics on GX:** pictures were compared with the software renderer on
  title and menu screens only. A game that reads its own frame back
  (`glCopyTexImage2D`) goes through a path no tried screen has used. Titles on
  the older renderer (PAC-MAN 1.0, Vortex) still draw in software.
* **Self-modifying code:** the recompiler notices stores made by translated
  code into translated code, not ones made by the interpreter or by file
  loads. Code overwritten that way would run stale.
* **Audio:** WAV only; `.m4a` and `.mp3` music is silent.
* The self updaters look at `quatric/fliwheel` releases.
