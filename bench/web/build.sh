#!/bin/bash
# Ölçüm sayfalarının iki wasm paketi: js/pkg (JavaScript API'si) ve bench/web/pkg (animasyonu Rust'ta süren sahneler).
set -euo pipefail; cd "$(dirname "$0")/../.."; js/build.sh; js/build.sh --bench
