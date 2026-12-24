#!/bin/sh
# Make a copy of the nightly std sources with libc corrected for the console C
# libraries. It only ever writes a new folder: ports/.std-2, or FLIWHEEL_STD.
# Change the number whenever the patch changes, so a stale copy is never used.
set -e
here=$(cd "$(dirname "$0")" && pwd); . "$here/env.sh"
out=${FLIWHEEL_STD:-$(cd "$here/.." && pwd)/.std-2}
if [ -e "$out" ]; then
    echo "$out already exists. Move it away, or set FLIWHEEL_STD to a new folder." >&2
    exit 1
fi
rustup toolchain install "$NIGHTLY" --profile minimal -c rust-src --no-self-update
src=$(rustc +"$NIGHTLY" --print sysroot)/lib/rustlib/src/rust/library
mkdir -p "$out"
cp -R "$src" "$out/library"
ver=$(awk '/^name = "libc"$/{getline; split($0,a,"\""); print a[2]; exit}' "$out/library/Cargo.lock")
cargo +"$NIGHTLY" fetch --quiet --manifest-path "$src/Cargo.toml" || true
crate=$(ls -d "$CARGO_HOME"/registry/src/*/libc-"$ver" 2>/dev/null | head -1)
[ -n "$crate" ] || { echo "libc $ver could not be fetched" >&2; exit 1; }
cp -R "$crate" "$out/libc"
python3 -I - "$out/libc/src/unix/newlib/mod.rs" "$out/library/Cargo.toml" <<'PY'
import sys

def edit(path, edits, append=''):
    s = open(path).read()
    for old, new in edits:
        assert s.count(old) == 1, (path, old)
        s = s.replace(old, new)
    open(path, 'w').write(s + append)

libc = [
    ('''        #[cfg(not(any(
            target_os = "espidf",
            all(target_arch = "powerpc", target_vendor = "nintendo")
        )))]
        pub ai_addr''', '''        #[cfg(not(target_os = "espidf"))]
        pub ai_addr'''),
    # The Switch (libnx): 16-bit dev_t and ino_t, 64-bit block sizes and counts.
    ('''if #[cfg(any(target_os = "espidf", target_os = "vita"))] {
        pub type dev_t''', '''if #[cfg(any(target_os = "espidf", target_os = "vita", target_arch = "aarch64"))] {
        pub type dev_t'''),
    ('pub type blkcnt_t = i32;', '''#[cfg(not(target_arch = "aarch64"))]
pub type blkcnt_t = i32;
#[cfg(target_arch = "aarch64")]
pub type blkcnt_t = i64;'''),
    ('pub type blksize_t = i32;', '''#[cfg(not(target_arch = "aarch64"))]
pub type blksize_t = i32;
#[cfg(target_arch = "aarch64")]
pub type blksize_t = i64;'''),
    # libogc2 and wut put the entry's whole stat between d_ino and d_type.
    ('''    pub struct dirent {
        pub d_ino: crate::ino_t,
        pub d_type: c_uchar,''', '''    pub struct dirent {
        pub d_ino: crate::ino_t,
        #[cfg(all(target_arch = "powerpc", target_vendor = "nintendo"))]
        pub d_stat: crate::stat,
        pub d_type: c_uchar,'''),
]
# std refers to these socket calls; nothing in the ports calls them.
sockets = '''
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
edit(sys.argv[1], libc, sockets)
edit(sys.argv[2], [('[patch.crates-io]', '[patch.crates-io]\nlibc = { path = "../libc" }')])
PY
echo "patched std in $out/library (libc $ver)"
