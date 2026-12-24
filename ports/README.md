# Console ports

The Rust emulator core (`core/`) is cross-compiled, with `std`, into a static
library (`ffi/`, C API in `include/fliwheel.h`). Each console adds a small C
frontend over the shared app in `common/`.

| Console | Build | Output | Run on the console or an emulator |
| --- | --- | --- | --- |
| Wii | `make -C ports/wii` | `boot.dol` (`sd:/apps/fliwheel/`) | not yet |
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
API on the build machine. `scripts/dolphin-test.sh` boots the Wii build in a
scriptable (Felk) Dolphin and saves screenshots; it has not produced a frame yet.

## Limits

* **DS:** this core does not fit. The DS has 4 MB of RAM, the game heap alone
  may grow to 64 MB, the program is about 2 MB, and Rust has no `std` there.
* **Speed** has not been measured on any console. The guest CPU is interpreted,
  so the 3DS (above all the old model) and the Wii may be too slow.
* **Audio:** WAV only; `.m4a` and `.mp3` music is silent.
* The self updaters look at `quatric/fliwheel` releases.
