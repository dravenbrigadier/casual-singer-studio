#!/bin/sh
# Compila il programma per Windows da Linux (Ubuntu): rustc-1.97, cargo-1.97, rust-1.97-src, mingw-w64.
set -e
cd "$(dirname "$0")/.."
export PATH=/usr/lib/rust-1.97/bin:$PATH RUSTC_BOOTSTRAP=1
GCC=$(dirname "$(x86_64-w64-mingw32-g++-posix -print-libgcc-file-name)")
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++-posix
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-g++-posix
export CXXSTDLIB_x86_64_pc_windows_gnu=static=stdc++
export RUSTFLAGS="-L native=$GCC -L native=/usr/x86_64-w64-mingw32/lib -C link-arg=-static-libstdc++ -C link-arg=-static-libgcc -C link-arg=-Wl,-Bstatic,-lwinpthread"
export MP3LAME_SYS_OVERRIDE_HOST=x86_64-w64-mingw32
cargo build --release -Zbuild-std=std,panic_unwind --target x86_64-pc-windows-gnu --target-dir target/win "$@"
