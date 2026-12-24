# Switch build: libnx, libswitchinput, libswitchupdate.
include ../scripts/common.mk
LIBNX   ?= $(DEVKITPRO)/libnx
CC      := $(DEVKITPRO)/devkitA64/bin/aarch64-none-elf-gcc
ARCH    := -march=armv8-a+crc+crypto -mtune=cortex-a57 -mtp=soft -fPIE
CFLAGS  := -O2 -Wall $(ARCH) -D__SWITCH__ -ffunction-sections -fdata-sections \
           -I../include -I../common -I$(LIBNX)/include \
           -I$(LIBS_DIR)/libswitchinput/include -I$(LIBS_DIR)/libswitchupdate/include
LDFLAGS := -specs=$(LIBNX)/switch.specs $(ARCH) -Wl,--gc-sections \
           -L$(LIBS_DIR)/libswitchinput/lib -L$(LIBS_DIR)/libswitchupdate/lib -L$(LIBNX)/lib
LIBS    := -lswitchinput -lswitchupdate -lnx -lm
RUSTLIB := $(CARGO_TARGET_DIR)/aarch64-nintendo-switch/release/libfliwheel_console.a
SRC     := main.c ../common/app.c ../common/mixer.c ../common/shims_switch.c

.PHONY: all rust libs clean
all: build/fliwheel.nro
rust:
	$(call cargo_std,$(PORTS)/targets/aarch64-nintendo-switch.json)
libs:
	$(MAKE) -C $(LIBS_DIR)/libswitchinput
	$(MAKE) -C $(LIBS_DIR)/libswitchupdate
build/fliwheel.elf: rust libs $(SRC)
	@mkdir -p build
	$(CC) $(CFLAGS) $(SRC) $(LDFLAGS) $(RUSTLIB) $(LIBS) -o $@
build/fliwheel.nro: build/fliwheel.elf
	$(DEVKITPRO)/tools/bin/nacptool --create fliwheel quatric 0.1.0 build/fliwheel.nacp
	$(DEVKITPRO)/tools/bin/elf2nro $< $@ --nacp=build/fliwheel.nacp --icon=$(LIBNX)/default_icon.jpg
clean:
	rm -rf build
