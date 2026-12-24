DEVKITARM ?= /opt/devkitpro/devkitARM
P := $(DEVKITARM)/bin/arm-none-eabi-
B := build/games/selftest/Executables

all: $(B)/selftest.bin

$(B)/selftest.bin: start.S main.c link.ld
	@mkdir -p $(B)
	@touch build/games/selftest/live-gl
	$(P)gcc -mcpu=arm7tdmi -marm -O2 -ffreestanding -nostdlib -Wl,--build-id=none -T link.ld start.S main.c -lgcc -o build/selftest.elf
	$(P)objcopy -O binary build/selftest.elf $@

# Run the self test on the build machine through the same C API.
HOSTLIBS := $(if $(filter Darwin,$(shell uname)),-framework CoreFoundation -liconv,-lpthread -ldl -lm)
check: all
	. ../scripts/env.sh && cd ../ffi && cargo +$${NIGHTLY} build --release
	. ../scripts/env.sh && cc -O2 -I../include hosttest.c $${CARGO_TARGET_DIR:-../ffi/target}/release/libfliwheel_console.a $(HOSTLIBS) -o build/hosttest
	./build/hosttest build/games/selftest build/host.ppm

clean:
	rm -rf build
