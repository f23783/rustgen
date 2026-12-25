#!/bin/bash
# wasm paketini derler: bench/web/pkg
set -euo pipefail; cd "$(dirname "$0")/../.."
want=$(awk '$0=="name = \"wasm-bindgen\""{getline; gsub(/version = |"/,""); print; exit}' Cargo.lock)
wb=.tools/bin/wasm-bindgen; [ -x "$wb" ] || wb=$(command -v wasm-bindgen || true)
have=; [ -z "$wb" ] || have=$("$wb" --version | awk '{print $2}')
if [ "$have" != "$want" ]; then
  found=bulunamadı; [ -z "$have" ] || found="bulunan: $have ($wb)"
  echo "hata: wasm-bindgen $want gerekli, $found." >&2
  echo "kur: cargo install wasm-bindgen-cli --version $want --locked" >&2; exit 1
fi
offline=(); [ "${RUSTGEN_OFFLINE:-}" != 1 ] || offline=(--offline)
CARGO_TARGET_DIR=target/web RUSTFLAGS="-C target-feature=+simd128,+bulk-memory" nice -n 15 cargo build --release "${offline[@]}" -p rustgen-web --target wasm32-unknown-unknown -j 8
"$wb" --target web --out-dir bench/web/pkg target/web/wasm32-unknown-unknown/release/rustgen_web.wasm
f=bench/web/pkg/rustgen_web_bg.wasm; echo "wasm: $(stat -c%s $f) bayt, gzip: $(gzip -9c $f | wc -c) bayt"
