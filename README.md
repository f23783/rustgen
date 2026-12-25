# rustgen

three.js'in sahne modeli (Scene, Mesh, Material, Camera), Rust'ta ve GPU'nun yönettiği bir çiziciyle. Tarayıcıda WebGPU (wasm, gzip 150 KB; glTF okuyucusuyla 534 KB), masaüstünde Vulkan/Metal/DX12.
Kullanıcı ayrı mesh'ler ekler; birleştirme, görünürlük testi ve yükleme motorun işidir.

## Ölçüm (2026-12-25)
RTX 4060 Laptop, Ryzen 7 7435HS, Chromium 159, three.js r188, 1280×720. Aynı sahne: 4 geometri, 8 PBR malzeme, 2 ışık.
Kare süresi ms, düşük iyi. "En iyi elle ayar": BatchedMesh; WebGPU/WebGL ve sıralama/ayıklama açık-kapalı seçeneklerinin ölçülen en hızlısı.

| Sahne | rustgen | three.js WebGPU mesh | three.js WebGL mesh | three.js en iyi elle ayar | ona göre |
|---|---|---|---|---|---|
| 10 bin, hepsi dönüyor | 1,9–2,1 | 37,4 | 12,2 | 3,7 (sıralama açık) | ~1,8× |
| 50 bin, hepsi dönüyor | 4,0–4,4 | 177,5 | 62,5 | 18,6 | ~4,3× |
| 100 bin, hepsi dönüyor | 8,4–8,9 | ölçülmedi | ölçülmedi | 42,2 | ~4,9× |
| 50 bin, yalnız kamera | 1,7 | 96,6 | 53,2 | 5,1 | ~3× |

Görüntü three.js ile eş: ortalama fark ≤ 0,034/255, piksellerin en çok %0,002'si 2/255'i aşıyor (10, 50 ve 100 bin nesne).

### Çok geometrili glTF sahnesi (v0.2)
2000 farklı geometri, 8 dokulu malzeme (renk, pürüz-metal, normal haritası). Kare süresi ms:

| Sahne | rustgen | three.js WebGPU mesh | three.js WebGL mesh | WebGPU BatchedMesh | WebGL BatchedMesh, sıralama kapalı |
|---|---|---|---|---|---|
| Yalnız kamera | 1,8 | 7,3 | 4,1 | 1,5 | **0,39** |
| Hepsi dönüyor | 1,8–2,0 | 11,6 | 5,4 | 1,8 | **0,70** |
| Ana iş parçacığı, dönüyor | **0,14–0,16** | 11,1 | 5,1 | 1,0 | 0,54 |

**Burada en hızlı kare elle ayarlı WebGL'dedir.** Tarayıcıda WebGPU'nun tabanı yüksek: 50 nesnelik sahnede bile rustgen 1,5, three.js WebGPU 1,2, WebGL 0,14 ms. rustgen'in 2000 geometri için bu tabanın üstüne eklediği süre ~0,3 ms.
glTF sahnelerinde görüntü farkı three.js WebGPU'ya göre ortalama ≤ 0,041/255, 2/255'i aşan piksel en çok %0,001.

### Gölge (v0.3)
Kare süresi ms. Güneş: 2048² tek harita; nokta: 1024² altı yüz. Herkes gölge düşürüyor ve alıyor.
"En iyi elle ayar": BatchedMesh çeşitlerinin en hızlısı; durağan sahnede harita `autoUpdate = false` ile bir kez çiziliyor.

| Sahne | rustgen | three.js WebGPU mesh | three.js WebGL mesh | en iyi elle ayar | ona göre |
|---|---|---|---|---|---|
| 50 bin dönüyor, güneş | 5,0–5,5 | 471,7 | 124,5 | 26,3 | ~5× |
| 50 bin, yalnız kamera, güneş | 1,8 | ölçülmedi | ölçülmedi | 7,4 | ~4× |
| 10 bin dönüyor, nokta ışığı | 2,6 | 119,2 | 38,4 | 7,5 | ~2,8× |
| 2000 farklı geometri dönüyor, güneş | 2,5 | 24,9 | 8,8 | **1,2** | 2,2× yavaş |
| 2000 farklı geometri dönüyor, nokta ışığı | 3,8 | ölçülmedi | ölçülmedi | **1,6** | 2,3× yavaş |

- 50 bin nesnede gölgenin bize maliyeti kare başına ~0,5–1 ms. Durağan sahnede harita kendiliğinden saklanır, yeniden çizilmez.
- **Zayıf nokta: çok sayıda farklı geometri.** Her farklı geometri, her gölge görünümünde ayrı bir dolaylı çizim. Burada uzman ayarlı WebGPU (1,5 ms) da önde.
- Görüntü three.js WebGPU ile eş: gölge deneme sahnesinde ortalama fark 0,000/255, diğerlerinde ≤ 0,037/255; 2/255'i aşan piksel en çok %0,006 (`docs/gorsel/golge.png`).
- Gölgesiz sahnelerde v0.2'ye göre yavaşlama yok (50 bin dönen: 3,9–4,0 ve 4,0 ms, yan yana).

Okurken:
- Dönen sahnelerde rustgen'in animasyon döngüsü de Rust'ta, three.js'inki JavaScript'te. Farkın bir kısmı buradan gelir; JS'ten sürülen rustgen henüz ölçülmedi.
- Tek makine, tek tarayıcı, az sayıda koşu. Ekrana sunma süresi hariç tutuldu.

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
