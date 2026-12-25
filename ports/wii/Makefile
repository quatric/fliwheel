# Wii build. Needs devkitPPC, libogc2, and nightly Rust with patched std
# (../scripts/setup-std.sh). LIBS_DIR holds libwiiinput and libwiiupdate.
include ../scripts/common.mk

LIBOGC   ?= $(DEVKITPRO)/libogc2/wii
CC       := $(DEVKITPPC)/bin/powerpc-eabi-gcc
ARCH     := -mrvl -mcpu=750 -meabi -mhard-float
CFLAGS   := -O2 -Wall $(ARCH) -DGEKKO -ffunction-sections -fdata-sections \
            -I../include -I../common -I$(LIBOGC)/include \
            -I$(LIBS_DIR)/libwiiinput/include -I$(LIBS_DIR)/libwiiupdate/include
LDFLAGS  := $(ARCH) -Wl,--gc-sections $(TLS_WRAP) -Wl,-Map,build/fliwheel.map \
            -L$(LIBS_DIR)/libwiiinput/lib -L$(LIBS_DIR)/libwiiupdate/lib -L$(LIBOGC)/lib
LIBS     := -lwiiupdate -linput-wii -lwiikeyboard -lfat -lwiiuse -lbte -logc -lm
# make GPU=0 keeps the software renderer (to compare pictures).
GPU      ?= 1
ifeq ($(GPU),1)
GPU_FEATURE := --features gx
endif
RUSTLIB  := $(CARGO_TARGET_DIR)/powerpc-nintendo-wii/release/libfliwheel_console.a
SRC      := main.c gpu.c ../common/app.c ../common/mixer.c ../common/shims.c
# make PROFILE=1 logs where the time goes (read it with ../scripts/profile.py).
ifdef PROFILE
CFLAGS   += -DFW_PROFILE
LDFLAGS  += -Wl,--wrap=c_decrementer_handler
SRC      += profile.c
endif

all: build/boot.dol

.PHONY: rust libs
rust:
	$(call cargo_std,$(PORTS)/targets/powerpc-nintendo-wii.json,--features jit $(GPU_FEATURE))
libs:
	$(MAKE) -C $(LIBS_DIR)/libwiiinput
	$(MAKE) -C $(LIBS_DIR)/libwiiupdate

build/fliwheel.elf: rust libs $(SRC)
	@mkdir -p build
	$(CC) $(CFLAGS) $(SRC) $(LDFLAGS) $(RUSTLIB) $(LIBS) -o $@

build/boot.dol: build/fliwheel.elf
	$(DEVKITPRO)/tools/bin/elf2dol $< $@

clean:
	rm -rf build
