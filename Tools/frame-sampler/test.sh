#!/bin/sh
set -eu
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
cargo build --locked --target wasm32-unknown-unknown
wasm-bindgen --target nodejs --out-dir "$CARGO_TARGET_DIR/js" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/frame_sampler.wasm"
node test.cjs
