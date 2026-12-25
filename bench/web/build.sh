#!/bin/bash
# wasm paketini derler: bench/web/pkg
set -euo pipefail; cd "$(dirname "$0")/../.."
CARGO_TARGET_DIR=target/web RUSTFLAGS="-C target-feature=+simd128,+bulk-memory" nice -n 15 cargo build --release --offline -p rustgen-web --target wasm32-unknown-unknown -j 8
.tools/bin/wasm-bindgen --target web --out-dir bench/web/pkg target/web/wasm32-unknown-unknown/release/rustgen_web.wasm
f=bench/web/pkg/rustgen_web_bg.wasm; echo "wasm: $(stat -c%s $f) bayt, gzip: $(gzip -9c $f | wc -c) bayt"
