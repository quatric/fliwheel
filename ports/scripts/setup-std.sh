#!/bin/sh
# Make a copy of the nightly std sources whose libc declares the socket calls
# for PowerPC Nintendo targets (std references them; nothing calls them).
set -e
here=$(cd "$(dirname "$0")" && pwd); . "$here/env.sh"
rustup toolchain install "$NIGHTLY" --profile minimal -c rust-src
src=$(rustc +"$NIGHTLY" --print sysroot)/lib/rustlib/src/rust/library
out="$here/../.std"
rm -rf "$out"; mkdir -p "$out"
cp -R "$src" "$out/library"
ver=$(awk '/^name = "libc"$/{getline; split($0,a,"\""); print a[2]; exit}' "$out/library/Cargo.lock")
cargo +"$NIGHTLY" fetch --quiet --manifest-path "$src/Cargo.toml" || true
crate=$(ls -d "$CARGO_HOME"/registry/src/*/libc-"$ver" 2>/dev/null | head -1)
[ -n "$crate" ] || { echo "libc $ver could not be fetched" >&2; exit 1; }
cp -R "$crate" "$out/libc"
python3 -I - "$out/libc/src/unix/newlib/mod.rs" <<'PY'
import sys, re
p = sys.argv[1]; s = open(p).read()
s = s.replace('''        #[cfg(not(any(
            target_os = "espidf",
            all(target_arch = "powerpc", target_vendor = "nintendo")
        )))]
        pub ai_addr''', '''        #[cfg(not(target_os = "espidf"))]
        pub ai_addr''')
# The Switch: 64-bit Horizon over newlib.
s = s.replace('any(target_arch = "arm", target_arch = "powerpc"))] {\n        pub type dev_t',
              'any(target_arch = "arm", target_arch = "powerpc", target_arch = "aarch64"))] {\n        pub type dev_t')
s += '''
#[cfg(all(target_arch = "powerpc", target_vendor = "nintendo"))]
extern "C" {
    pub fn bind(fd: c_int, addr: *const sockaddr, len: socklen_t) -> c_int;
    pub fn connect(fd: c_int, addr: *const sockaddr, len: socklen_t) -> c_int;
    pub fn socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int;
    pub fn accept(fd: c_int, addr: *mut sockaddr, len: *mut socklen_t) -> c_int;
    pub fn getpeername(fd: c_int, addr: *mut sockaddr, len: *mut socklen_t) -> c_int;
    pub fn getsockname(fd: c_int, addr: *mut sockaddr, len: *mut socklen_t) -> c_int;
    pub fn sendto(fd: c_int, buf: *const c_void, len: size_t, flags: c_int, addr: *const sockaddr, alen: socklen_t) -> isize;
    pub fn recvfrom(fd: c_int, buf: *mut c_void, len: size_t, flags: c_int, addr: *mut sockaddr, alen: *mut socklen_t) -> isize;
    pub fn getaddrinfo(node: *const c_char, service: *const c_char, hints: *const addrinfo, res: *mut *mut addrinfo) -> c_int;
    pub fn freeaddrinfo(res: *mut addrinfo);
}
'''
open(p, 'w').write(s)
PY
printf '\n' >> "$out/library/Cargo.toml"
python3 -I - "$out/library/Cargo.toml" <<'PY'
import sys
p = sys.argv[1]; s = open(p).read()
assert '[patch.crates-io]' in s
s = s.replace('[patch.crates-io]', '[patch.crates-io]\nlibc = { path = "../libc" }', 1)
open(p, 'w').write(s)
PY
echo "patched std in $out/library (libc $ver)"
