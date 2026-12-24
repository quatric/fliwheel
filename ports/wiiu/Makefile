# Wii U (Aroma) build, laid out like quatric/GodModeU: wut, a .wuhb, libwiiuinput
# and libwiiuupdate. The Rust core is the same PowerPC library the Wii links.
include ../scripts/common.mk
export WUT_ROOT ?= $(DEVKITPRO)/wut
include $(WUT_ROOT)/share/wut_rules

CFLAGS  := -O2 -Wall $(MACHDEP) -D__WIIU__ -ffunction-sections -fdata-sections \
           -I../include -I../common -Igmu -I$(WUT_ROOT)/include \
           -I$(LIBS_DIR)/libwiiuinput/include -I$(LIBS_DIR)/libwiiuupdate/include
LDFLAGS := $(RPXSPECS) $(MACHDEP) -Wl,--gc-sections $(TLS_WRAP) \
           -L$(LIBS_DIR)/libwiiuinput/lib -L$(LIBS_DIR)/libwiiuupdate/lib -L$(WUT_ROOT)/lib
LIBS    := -linput-wiiu -lwiiuupdate -lwut -lm
RUSTLIB := $(CARGO_TARGET_DIR)/powerpc-nintendo-wii/release/libfliwheel_console.a
SRC     := main.c gmu/screen.c gmu/asnd.c ../common/app.c ../common/mixer.c ../common/shims.c

.PHONY: all rust libs clean
.DEFAULT_GOAL := all
all: build/fliwheel.wuhb

rust:
	$(call cargo_std,$(PORTS)/targets/powerpc-nintendo-wii.json)
libs:
	$(MAKE) -C $(LIBS_DIR)/libwiiuinput PMIC_FIRM=none
	$(MAKE) -C $(LIBS_DIR)/libwiiuupdate

build/fliwheel.elf: rust libs $(SRC)
	@mkdir -p build
	$(CC) $(CFLAGS) $(SRC) $(LDFLAGS) $(RUSTLIB) $(LIBS) -o $@

build/fliwheel.rpx: build/fliwheel.elf
	cp $< build/fliwheel.strip.elf
	$(STRIP) -g -R .note.GNU-stack build/fliwheel.strip.elf
	elf2rpl build/fliwheel.strip.elf $@

build/fliwheel.wuhb: build/fliwheel.rpx
	wuhbtool $< $@ --name=fliwheel --short-name=fliwheel --author=quatric

clean:
	rm -rf build
