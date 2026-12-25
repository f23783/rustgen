# rustgen

three.js'in sahne modeli (Scene, Mesh, Material, Camera), Rust'ta ve GPU'nun yönettiği bir çiziciyle. Tarayıcıda WebGPU (wasm, gzip 549 KB, glTF okuyucusu dahil), masaüstünde Vulkan/Metal/DX12.
Kullanıcı ayrı mesh'ler ekler; birleştirme, görünürlük testi ve yükleme motorun işidir.

## Ölçüm (v0.4, 2026-12-26)
RTX 4060 Laptop, Ryzen 7 7435HS, Chromium 159, three.js r188, 1280×720, PBR malzemeler. Kare süresi ms, düşük iyi. Her hücre: **motor / sunum**.
- **motor:** tuval takası olmadan, en çok 8 kare uçuşta. Yalnız motorun hızı.
- **sunum:** tuval sayfada, `requestAnimationFrame` ile, vsync kapalı (Xvfb). Kullanıcının gördüğüne en yakın olan.
- **en iyi elle ayar:** o sahnede ölçülen en hızlı three.js `BatchedMesh` çeşidi; hepsinde WebGL çıktı.

### Çok nesne: 4 geometri, 8 malzeme
| Sahne | rustgen | three.js en iyi elle ayar | three.js WebGL mesh | three.js WebGPU mesh |
|---|---|---|---|---|
| 50 bin dönüyor | **2,9–3,3 / 10–11** | 18–19 / 60–67 | 67 / 69 | 194 / 201 |
| 50 bin dönüyor, güneş gölgesi | **2,9–3,3 / 13–14** | 24–25 / 68–74 | 136 / 143 | 517 / 571 |
| 50 bin, yalnız kamera | **0,65 / 2,5** | 4,1 / 9,3 | – | – |
| 50 bin, yalnız kamera, güneş gölgesi | **0,77 / 2,3** | 4,0 / 9,6 | – | – |
| 10 bin dönüyor, nokta ışığı gölgesi (6 yüz) | **0,85 / 3,0–3,5** | 8,5–9,5 / 25–26 | 36 / 62 | 108 / 122 |

### Çok geometri: 2000 farklı geometri, 8 dokulu malzeme
| Sahne | rustgen | rustgen v0.3 | three.js en iyi elle ayar | three.js WebGL mesh | three.js WebGPU mesh |
|---|---|---|---|---|---|
| dönüyor | **0,41** / 2,2 | 0,46 / 2,6–2,8 | 0,62–0,75 / **1,5** | 5,5 / 8,7 | 13 / 15 |
| dönüyor, güneş gölgesi | **0,76** / 2,2–2,6 | 0,87 / 3,2–3,8 | 1,05 / 2,3 | 11 / 27 | 30 / 32 |
| dönüyor, nokta ışığı gölgesi | **1,1 / 2,4–2,6** | 2,8 / 5,8 | 1,8 / 3,4–3,6 | 19 / 51 | 43 / 49 |
| yalnız kamera | 0,40 / 2,0 | 0,39 / 2,3 | **0,29 / 1,2** | – | – |

**Küçük ve gölgesiz sahnede ekrana ulaşan kare elle ayarlı WebGL'de daha hızlı.** Tarayıcıda WebGPU tuvalini sunmak tek başına ~2 ms; WebGL'de ~1 ms. rustgen'in kendi payı bunun içinde 0,4 ms.

Okurken:
- Dönen sahnelerde rustgen'in animasyon döngüsü de Rust'ta, three.js'inki JavaScript'te. Farkın bir kısmı buradan gelir; JS'ten sürülen rustgen ölçülmedi.
- 50 bin dönen nesnede sunum, iki tarafta da motordan ~3 kat uzun. Nedenini bulmadım; bu makineye ya da Xvfb'ye özgü olabilir.
- Tek makine, tek tarayıcı, 1–2 koşu; ölçerken başka uygulamalar açıktı.
- v0.1–v0.3'te verilen süreler farklı bir kuralla ölçülmüştü, bu tabloyla karşılaştırılamaz. `bench/results/v03-*` içindeki three.js WebGPU gölge süreleri eksik çizim içerebilir (`bench/deney/RAPOR.md`).

**Görüntü** three.js WebGPU ile eş: sekiz deneme sahnesinde ortalama fark ≤ 0,037/255, 2/255'i aşan piksel en çok %0,006.

Tekrar: `bench/web/build.sh && cd bench/web && node run.mjs rustgen:dynamic:50000 webgl-nosort-batched:dynamic:50000`

## Kurulum
Gerekenler: Rust 1.100.1 (denenen sürüm), Node 22+. Ölçüm ve görüntü için ayrıca chromium, Xvfb ve WebGPU destekli GPU.
Deneme modelleri için Python 3, numpy, Pillow.

```sh
rustup target add wasm32-unknown-unknown
# sürüm Cargo.lock'taki wasm-bindgen ile aynı olmalı
cargo install wasm-bindgen-cli --version 0.2.131 --locked
cargo test -p rustgen-core -p rustgen-gltf
cargo test -p rustgen-render                  # Vulkan/Metal/DX12 aygıtı ister
bench/web/build.sh                            # wasm; çevrimdışı: RUSTGEN_OFFLINE=1
(cd bench/web && npm ci)
python3 -I bench/models/uret.py 500 2000      # deneme modelleri
(cd bench/web && node run.mjs rustgen:dynamic:50000 webgl-nosort-batched:dynamic:50000)
```

## Gölge
```rust
let sun = Vec3::new(3., 5., 2.);
scene.lights.push(Light::Directional { color: Vec3::ONE, intensity: 2.5, direction: sun,
    shadow: Some(Shadow { map_size: 2048, ..Shadow::around(Vec3::ZERO, 10., sun) }) });
scene.set_shadow(mesh, true, true)?;   // düşür, al; three.js gibi ikisi de başta kapalı
```
Yönlü ve nokta ışığı, three.js'in varsayılan PCF süzgeci. Nokta ışıklarının hepsi en büyük `map_size`'ı kullanır. Karşılaştırma: `node run.mjs rustgen:static:@golge:ikisi webgpu:static:@golge:ikisi --hizli --shot=/tmp/x`.

## glTF
`rustgen_gltf::load_file("model.glb", &mut scene)`. GLB ve JSON, PNG/JPEG, beş PBR haritası, maske ve saydamlık, köşe rengi, nokta/yön ışığı, unlit, uv dönüşümü. Yok sayılan her özellik `Loaded::warnings`'e yazılır.
Deneme modelleri: `python3 -I bench/models/uret.py 500 2000`; karşılaştırma: `node run.mjs rustgen:static:@ozellik webgpu:static:@ozellik --shot=/tmp/x` ve `bench/fark.py`.

## Yok (henüz)
Ortam haritası (metal yüzeyler bu yüzden koyu), VSM ve basit gölge süzgeci, basamaklı gölge, animasyon, iskelet, morph, Draco/meshopt/KTX2, spot ışık, WebGL2 yedeği, JavaScript API'si. Dokular CPU belleğinde de kalır.

Tasarım: `docs/TASARIM.md`. Lean ispatları: `.lean-algo/`. Gölgelendirme three.js'ten uyarlandı (MIT, `crates/rustgen-render/src/shaders/three-LICENSE`).
