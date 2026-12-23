#!/bin/sh
# Builds vow: first the compiler in Rust, then the one in Vow with it.
set -e
cd "$(dirname "$0")"
cargo build --release
target/release/vow build compiler/main.vow -o vow
echo "To use it anywhere: sudo ln -sf \"$PWD/vow\" /usr/local/bin/vow"
