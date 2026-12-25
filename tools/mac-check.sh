#!/usr/bin/env bash
# Clippy for macOS without a Mac: every crate and every test is compiled for Apple Silicon and judged, nothing is linked and nothing runs.
# Needs `rustup target add aarch64-apple-darwin` and zig (https://ziglang.org), by HEX_ZIG or in PATH.
#
#   tools/mac-check.sh <out> [-p crate ...]         without a crate: the whole workspace. <out> holds the target folder and caches (about 5 GB)
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -ge 1 ] || { sed -n 2,6p "$0"; exit 2; }
mkdir -p "$1/bin" "$1/sdk" "$1/zig"
out=$(cd "$1" && (pwd -W 2>/dev/null || pwd))   # Windows programs want C:/..., not /c/...
shift
exe=; [ "${OS:-}" = Windows_NT ] && exe=.exe
[ "$out/bin/clang$exe" -nt "$root/tools/mac-check/cc.rs" ] || rustc -O --edition 2021 -o "$out/bin/clang$exe" "$root/tools/mac-check/cc.rs"
cp "$out/bin/clang$exe" "$out/bin/ar$exe"

export CC_aarch64_apple_darwin="$out/bin/clang$exe" CXX_aarch64_apple_darwin="$out/bin/clang$exe" AR_aarch64_apple_darwin="$out/bin/ar$exe"
# an empty folder: without the variable the build scripts look for Xcode
export SDKROOT="$out/sdk" ZIG_LOCAL_CACHE_DIR="$out/zig" ZIG_GLOBAL_CACHE_DIR="$out/zig" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
[ $# -gt 0 ] || set -- --workspace --exclude hex-e2e --exclude hex-perf
cd "$root"
cargo clippy --keep-going "$@" --all-targets --target aarch64-apple-darwin -- -D warnings
