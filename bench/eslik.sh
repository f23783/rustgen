#!/bin/bash
# Piksel eşliği: her sahneyi rustgen'in JavaScript API'si ve three.js WebGPU ile çizip karşılaştırır. Süre ölçmez; üç tarayıcı birlikte çalışır.
# Kullanım: bench/eslik.sh [--motor=rustgen] [sahne ...]   sahne: run.mjs işinin motorsuz hali, ör. static:@golge:ikisi
set -uo pipefail; cd "$(dirname "$0")/web"; motor=rustgen-js; case "${1:-}" in --motor=*) motor=${1#*=}; shift;; esac
out=$(mktemp -d); trap 'rm -rf "$out"' EXIT
[ $# -gt 0 ] || set -- 0:!api 1:!api 2:!api 3:!api static:2000 dynamic:2000 static:2000:ikisi static:@ozellik dynamic:@ozellik::isik static:@golge:ikisi static:@golge:gunes static:@metal::arka-don static:@metal::bulanik static:@ton:::aces static:@ton:::agx-1.5 'dynamic:!karakter-1' 'gecis:!karakter-9:ikisi' 'dynamic:!karakter-25:gunes:arka:aces' '0:!morf' '1:!morf' 'dynamic:!yuz-4' 'gecis:!yuz-9:ikisi'
for k in 0 1 2; do
  jobs=(); i=0; for s in "$@"; do [ $((i++ % 3)) = $k ] && jobs+=("$motor:$s" "webgpu:$s"); done
  [ ${#jobs[@]} = 0 ] || timeout 150 node run.mjs "${jobs[@]}" --hizli --shot="$out" 2>&1 | grep -E '"error"' &
done; wait
kotu=0; for f in "$out/$motor"-*.png; do
  ad=$(basename "${f#"$out/$motor-"}" .png); r=$(python3 -I ../fark.py "$out/webgpu-$ad.png" "$f") || { kotu=1; continue; }; echo "$ad: ${r#*  }"
  python3 -c 'import sys,re; sys.exit(float(re.search(r">2: %([\d.]+)",sys.argv[1])[1])>.05)' "$r" || { echo "  ^ FARKLI"; kotu=1; }
done; exit $kotu
