#!/bin/sh
# Build the model for the browser and wrap it so a page can load it with <script>.
# Needs: rustup target add wasm32-unknown-unknown
set -e
cd "$(dirname "$0")/.."
cargo build --release --lib --target wasm32-unknown-unknown
wasm="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/wofost.wasm"
printf 'const WOFOST_WASM="%s";\n' "$(base64 < "$wasm" | tr -d '\n')" > demo/wofost-wasm.js
