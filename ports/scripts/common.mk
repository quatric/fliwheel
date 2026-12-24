# Shared by every console Makefile.
PORTS    := $(abspath $(dir $(lastword $(MAKEFILE_LIST)))..)
DEVKITPRO ?= /opt/devkitpro
DEVKITPPC ?= $(DEVKITPRO)/devkitPPC
DEVKITARM ?= $(DEVKITPRO)/devkitARM
export DEVKITPRO DEVKITPPC DEVKITARM
# FLIWHEEL_CACHE moves the toolchain and build output off the system disk.
ifneq ($(FLIWHEEL_CACHE),)
export RUSTUP_HOME ?= $(FLIWHEEL_CACHE)/rustup
export CARGO_HOME ?= $(FLIWHEEL_CACHE)/cargo
export CARGO_TARGET_DIR ?= $(FLIWHEEL_CACHE)/target
endif
export CARGO_TARGET_DIR ?= $(PORTS)/target
NIGHTLY ?= nightly
# Where setup-std.sh put the patched std.
FLIWHEEL_STD ?= $(PORTS)/.std-2
export PATH := $(HOME)/.cargo/bin:$(DEVKITPPC)/bin:$(DEVKITARM)/bin:$(DEVKITPRO)/devkitA64/bin:$(DEVKITPRO)/tools/bin:$(PATH)
LIBS_DIR ?= $(PORTS)/lib

# For the SDKs without pthread keys (see common/shims.c).
TLS_WRAP := -Wl,--wrap=pthread_key_create,--wrap=pthread_key_delete,--wrap=pthread_setspecific,--wrap=pthread_getspecific

define cargo_std
	cd $(PORTS)/ffi && __CARGO_TESTS_ONLY_SRC_ROOT=$(FLIWHEEL_STD)/library cargo +$(NIGHTLY) build --release \
		-Zbuild-std=std,panic_abort -Zjson-target-spec --target $(abspath $(1)) $(2)
endef

define cargo_std_builtin
	cd $(PORTS)/ffi && __CARGO_TESTS_ONLY_SRC_ROOT=$(FLIWHEEL_STD)/library cargo +$(NIGHTLY) build --release \
		-Zbuild-std=std,panic_abort --target $(1)
endef
