#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

target_dir="${CARGO_TARGET_DIR:-target}"
RUSTFLAGS="-C target-feature=+simd128" nice -n 10 cargo build -p tenths --profile wasm-release --target wasm32-unknown-unknown -j 6
rm -rf dist
wasm-bindgen --target web --no-typescript --remove-name-section --out-dir dist --out-name tenths \
  "$target_dir/wasm32-unknown-unknown/wasm-release/tenths.wasm"
sed "s/WASM_SIZE/$(stat -c %s dist/tenths_bg.wasm)/" web/index.html > dist/index.html
cp web/worker.js crates/tenths/assets/clouds-*.png dist/
