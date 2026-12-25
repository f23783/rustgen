# ucgen

three.js'in sahne modeli (Scene, Mesh, Material, Camera), Rust'ta ve GPU'nun yönettiği bir çiziciyle. Tarayıcıda WebGPU (wasm, gzip 106 KB), masaüstünde Vulkan/Metal/DX12.
Kullanıcı ayrı mesh'ler ekler; birleştirme, görünürlük testi ve yükleme motorun işidir.

## Ölçüm (2026-12-25)
RTX 4060 Laptop, Ryzen 7 7435HS, Chromium 159, three.js r188, 1280×720. Aynı sahne: 4 geometri, 8 PBR malzeme, 2 ışık.
Kare süresi ms, düşük iyi. "En iyi elle ayar": BatchedMesh; WebGPU/WebGL ve sıralama/ayıklama açık-kapalı seçeneklerinin ölçülen en hızlısı.

| Sahne | ucgen | three.js WebGPU mesh | three.js WebGL mesh | three.js en iyi elle ayar | ona göre |
|---|---|---|---|---|---|
| 10 bin, hepsi dönüyor | 1,9–2,1 | 37,4 | 12,2 | 3,7 (sıralama açık) | ~1,8× |
| 50 bin, hepsi dönüyor | 4,0–4,4 | 177,5 | 62,5 | 18,6 | ~4,3× |
| 100 bin, hepsi dönüyor | 8,4–8,9 | ölçülmedi | ölçülmedi | 42,2 | ~4,9× |
| 50 bin, yalnız kamera | 1,7 | 96,6 | 53,2 | 5,1 | ~3× |

Görüntü three.js ile eş: ortalama fark ≤ 0,034/255, piksellerin en çok %0,002'si 2/255'i aşıyor (10, 50 ve 100 bin nesne).

Okurken:
- Dönen sahnelerde ucgen'in animasyon döngüsü de Rust'ta, three.js'inki JavaScript'te. Farkın bir kısmı buradan gelir; JS'ten sürülen ucgen henüz ölçülmedi.
- Tek makine, tek tarayıcı, az sayıda koşu. Ekrana sunma süresi hariç tutuldu.
- Her nesnesi farklı geometri olan sahne ölçülmedi: orada çizim sayısı artar, kazanç düşer.

Tekrar: `bench/web/build.sh && cd bench/web && node run.mjs ucgen:dynamic:50000 webgl-nosort-batched:dynamic:50000`

## Yok (henüz)
Doku, gölge, saydamlık, glTF, skinning, WebGL2 yedeği, JavaScript API'si. Düğüm ekleme/silme bütün sahneyi (geometri dahil) yeniden yükler.

Tasarım: `docs/TASARIM.md`. Lean ispatları: `.lean-algo/`. Gölgelendirme three.js'ten uyarlandı (MIT, `crates/ucgen-render/src/shaders/three-LICENSE`).
