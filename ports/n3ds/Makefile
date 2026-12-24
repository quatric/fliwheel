# 3DS build (.3dsx): libctru and lib3dsupdate.
include ../scripts/common.mk
CTRULIB ?= $(DEVKITPRO)/libctru
CC      := $(DEVKITARM)/bin/arm-none-eabi-gcc
ARCH    := -march=armv6k -mtune=mpcore -mfloat-abi=hard -mtp=soft
CFLAGS  := -O2 -Wall $(ARCH) -D__3DS__ -ffunction-sections -fdata-sections \
           -I../include -I../common -I$(CTRULIB)/include -I$(LIBS_DIR)/lib3dsupdate/include
LDFLAGS := -specs=3dsx.specs $(ARCH) -Wl,--gc-sections $(TLS_WRAP) \
           -L$(LIBS_DIR)/lib3dsupdate/lib -L$(CTRULIB)/lib
LIBS    := -l3dsupdate -lctru -lm
RUSTLIB := $(CARGO_TARGET_DIR)/armv6k-nintendo-3ds/release/libfliwheel_console.a
SRC     := main.c ../common/app.c ../common/mixer.c ../common/shims.c

.PHONY: all rust libs clean
all: build/fliwheel.3dsx
rust:
	$(call cargo_std_builtin,armv6k-nintendo-3ds)
libs:
	$(MAKE) -C $(LIBS_DIR)/lib3dsupdate
build/fliwheel.elf: rust libs $(SRC)
	@mkdir -p build
	$(CC) $(CFLAGS) $(SRC) $(LDFLAGS) $(RUSTLIB) $(LIBS) -o $@
build/fliwheel.3dsx: build/fliwheel.elf
	$(DEVKITPRO)/tools/bin/smdhtool --create fliwheel "iPod click wheel games" quatric $(CTRULIB)/default_icon.png build/fliwheel.smdh
	$(DEVKITPRO)/tools/bin/3dsxtool $< $@ --smdh=build/fliwheel.smdh
clean:
	rm -rf build
