#!/bin/bash
# wasm paketini js/pkg'ye derler. --bench: bench/web sayfalarının sınıflarıyla birlikte bench/web/pkg'ye.
set -euo pipefail; cd "$(dirname "$0")/.."
out=js/pkg; features=(); [ "${1:-}" != --bench ] || { out=bench/web/pkg; features=(--features bench); }
want=$(awk '$0=="name = \"wasm-bindgen\""{getline; gsub(/version = |"/,""); print; exit}' Cargo.lock)
wb=.tools/bin/wasm-bindgen; [ -x "$wb" ] || wb=$(command -v wasm-bindgen || true)
have=; [ -z "$wb" ] || have=$("$wb" --version | awk '{print $2}')
if [ "$have" != "$want" ]; then
  found=bulunamadı; [ -z "$have" ] || found="bulunan: $have ($wb)"
  echo "hata: wasm-bindgen $want gerekli, $found." >&2
  echo "kur: cargo install wasm-bindgen-cli --version $want --locked" >&2; exit 1
fi
offline=(); [ "${RUSTGEN_OFFLINE:-}" != 1 ] || offline=(--offline)
# Panik iletilerindeki kaynak yolları derleyenin klasörlerini göstermesin.
remap="--remap-path-prefix=$PWD= --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src= --remap-path-prefix=$(rustc --print sysroot)=rust"
CARGO_TARGET_DIR=target/web RUSTFLAGS="-C target-feature=+simd128,+bulk-memory $remap" nice -n 15 cargo build --release "${offline[@]}" "${features[@]}" -p rustgen-web --target wasm32-unknown-unknown -j 8
"$wb" --target web --out-dir "$out" target/web/wasm32-unknown-unknown/release/rustgen_web.wasm
f=$out/rustgen_web_bg.wasm; echo "$f: $(stat -c%s "$f") bayt, gzip: $(gzip -9c "$f" | wc -c) bayt"
[ "$out" != js/pkg ] || node js/lisans.mjs
