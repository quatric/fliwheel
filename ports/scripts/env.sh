# Sourced by the port scripts. Set FLIWHEEL_CACHE to keep the Rust toolchain
# and build output in one place (for example on an external disk).
if [ -n "$FLIWHEEL_CACHE" ]; then
    export RUSTUP_HOME="${RUSTUP_HOME:-$FLIWHEEL_CACHE/rustup}"
    export CARGO_HOME="${CARGO_HOME:-$FLIWHEEL_CACHE/cargo}"
    export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$FLIWHEEL_CACHE/target}"
fi
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export PATH="$HOME/.cargo/bin:$CARGO_HOME/bin:$PATH"
NIGHTLY="${NIGHTLY:-nightly}"
