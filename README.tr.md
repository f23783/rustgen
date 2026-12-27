# rustgen

[English](README.md) · Güncel ve esas belge İngilizce olandır; bu metin v0.10 sürümüne aittir.

three.js'in sahne modeli (Scene, Mesh, Material, Camera), Rust'ta ve GPU'nun yönettiği bir çiziciyle. Tarayıcıda WebGPU (wasm, gzip 650 KB, glTF okuyucusu dahil), masaüstünde Vulkan/Metal/DX12.
Kullanıcı ayrı mesh'ler ekler; birleştirme, görünürlük testi ve yükleme motorun işidir.
**JavaScript'ten** three.js adlarıyla kullanılır, çoğu sahnede yalnız `import` satırı değişir: [js/README.md](js/README.md).
npm'de: [`npm install rustgen`](https://www.npmjs.com/package/rustgen) (TypeScript tipleri içinde).

```js
import * as THREE from 'rustgen';
const renderer = new THREE.WebGPURenderer(); await renderer.init();
const mesh = new THREE.Mesh(new THREE.TorusKnotGeometry(), new THREE.MeshStandardMaterial({ color: 'teal' })); scene.add(mesh);
renderer.setAnimationLoop(t => { mesh.rotation.y = t / 1000; renderer.render(scene, camera); });
```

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

### Ortam haritası (v0.5)
Aynı sahneler, 1024×512 HDR harita hem aydınlatıyor hem arka planda. Bir kez süzülür, sonra piksel başına iki küp okuması.

| Sahne | rustgen, haritasız | rustgen, haritalı | three.js en iyi elle ayar, haritalı | three.js WebGL mesh | three.js WebGPU mesh |
|---|---|---|---|---|---|
| 50 bin dönüyor | 2,6–2,7 / 9–10 | **2,7–2,8 / 9,2–9,5** | 16–17 / 50–55 | 66 / 74 | 171 / 186 |
| 2000 farklı geometri dönüyor | 0,38 / 1,7 | **0,45** / 1,6–1,7 | 0,54–0,55 / **1,2** | 5,3 / 11 | 13 / 14 |
| 28 metal küre, durağan | – | **0,11** / 1,7 | – | 0,17 / **0,9** | 0,26 / 1,5 |

### Ton eşleme (v0.6)
Eğri ayrı bir ekran geçişi istemez: opak karede doğrudan parça gölgelendiricisinde uygulanır. Bedeli ölçüm gürültüsünün içinde. ACES açık:

| Sahne | rustgen, kapalı | rustgen, ACES | three.js en iyi elle ayar, ACES | three.js WebGPU mesh, ACES |
|---|---|---|---|---|
| 50 bin dönüyor | 2,7–2,8 / 9,2–10,5 | **2,6–2,8 / 9,4–9,7** | 20–22 / 55–56 | 162 / 174 |
| 2000 farklı geometri dönüyor, ortam haritalı | 0,46–0,49 / 1,8–2,0 | **0,48–0,50** / 1,7–2,1 | 0,54–0,78 / **1,2–1,8** | – |

### JavaScript API'si (v0.7)
three.js'in ölçüm sayfası olduğu gibi, yalnız modül farklı: animasyon döngüsü de sahne kurulumu da aynı JavaScript kodu. 50 bin ayrı nesne:

| Sahne | rustgen, JS'ten | rustgen, Rust'tan | three.js en iyi elle ayar | three.js WebGL mesh | three.js WebGPU mesh |
|---|---|---|---|---|---|
| dönüyor | **5,3–5,5 / 11** | 2,8 / 10 | 22 / 59 | 58–60 / 69–71 | 175–182 / 197–202 |
| dönüyor, güneş gölgesi | **6,2–6,3 / 13–14** | – | 24 / 67 | – | – |
| yalnız kamera | **0,63 / 1,8–1,9** | 0,68 / 2,2 | – | – | – |
| her karede 200 nesne siliniyor, 200 ekleniyor | **3,2 / 12–13** | – | – | 60–65 / 67–68 | – |
| 2000 farklı geometri dönüyor | **0,41** / 1,9–2,2 | 0,41 / 2,0 | 0,62–0,66 / **1,3–1,4** | 5,3–5,6 / 8,2–8,4 | – |

JS'ten sürmenin bedeli yalnız kıpırdayan nesne başınadır, ~50 ns: yazma, aktarma, Euler → dördey. v0.8'de aynı makinede dönüşümlü ölçüm: dönme 5,5–5,7 (v0.7: 5,5), 200 ekle/çıkar 3,5 (v0.7: 3,3), yalnız kamera aynı.

![10.000 ayrı mesh, JavaScript'ten sürülüyor](docs/gorsel/js.png)

### Animasyon ve iskelet (v0.8)
Her biri kendi iskeleti (42 kemik), kendi `AnimationMixer`'ı ve kendi hızı olan 500 karakter; 9 bin köşe, iki malzeme. Kod iki motorda aynı JavaScript: `GLTFLoader`, `SkeletonUtils.clone`, `mixer.update`.

| Sahne | rustgen, JS'ten | three.js WebGL | three.js WebGPU |
|---|---|---|---|
| 500 karakter oynuyor | **2,1–2,2 / 5,2–5,7** | 26–32 / 30–34 | 32–35 / 34–37 |
| oynuyor, güneş gölgeli | **3,2–3,3 / 6,5** | 31–35 / 58–59 | 41–48 / 45–55 |
| kemikler duruyor, yalnız kamera | **2,0 / 2,2–2,3** | 20–21 / 29–31 | 31 / 34 |
| 10 karakter oynuyor | **0,13** / 1,8–2,0 | 0,30–0,37 / **1,1–1,2** | 0,53 / 1,8 |

İki tur, ikincisi ters sırayla (`bench/results/v08-temiz.jsonl`); tek değerli WebGPU hücreleri tek koşu. `v08-animasyon.jsonl` aynı GPU'da oyun açıkken alındı, süreleri 1,2–2,9 kat uzundur.

rustgen'de sahnenin tamamı üç çizim komutu. three.js'in `BatchedMesh` ve `InstancedMesh`'i iskelet desteklemiyor, bu yüzden elle ayar sütunu da yok.

![Aynı sahnede 25 karakter: üç klip, güneş gölgesi, HDR arka plan, ACES](docs/gorsel/karakter.png)

### Morph hedefleri (v0.9)
52 hedefli 500 yüz, her birinin kendi `AnimationMixer`'ı: 6 bin köşe, aynı anda ortalama 12 hedef etkin, bir köşeyi ortalama 7 hedef oynatıyor.

| Sahne | rustgen, JS'ten | three.js elle ayar | three.js WebGPU mesh | three.js WebGL mesh |
|---|---|---|---|---|
| 500 yüz oynuyor | **1,5–1,6 / 2,2–2,7** | 7,2 / 8,5 | 8,1–8,2 / 11 | 7,7–7,8 / 24 |
| oynuyor, güneş gölgeli | **2,8–2,9 / 3,4** | 11 / 13 | 13–14 / 18–19 | 17 / 47 |
| ağırlıklar duruyor, yalnız kamera | **1,5 / 1,8** | – | 6,8–7,0 / 7,8–8,2 | 7,7–7,8 / 24–25 |
| 10 yüz oynuyor | **0,11–0,12** / 1,6–1,8 | – | 0,23–0,24 / 1,4–1,5 | 0,21 / **0,86–0,93** |

Elle ayar: `InstancedMesh.setMorphAt`, WebGPU'da (WebGL'de 12 / 14). İki tur, ikincisi ters sırayla (`bench/results/v09-morph.jsonl`).
Kazanç GPU'dadır: köşe yalnız hem etkin hem onu gerçekten oynatan hedefleri okur. Model üretilmiştir (`bench/models/uret.py`); her hedefin bütün köşeleri oynattığı bir modelde fark küçülür. Morph'suz sahnelerin hızı v0.8 ile aynı.

![Morph: göreli, mutlak, renkli, saydam, maskeli ve iskeletli mesh'ler](docs/gorsel/morph.png)

### Gerçek model: DamagedHelmet
Khronos'un deneme modeli (tek nesne, 15 bin üçgen, 5 JPEG doku), güneş gölgesi ve HDR haritayla. Beş açıda görüntü three.js WebGPU ile eş (ortalama fark ≤ 0,013/255), uyarı yok.

| | rustgen | three.js WebGL | three.js WebGPU |
|---|---|---|---|
| durağan | 0,12 / 1,8–2,1 | **0,12 / 0,8** | 0,21–0,22 / 1,6 |
| ilk kareye kadar | 530–610 ms | 420–510 ms | 430–590 ms |

**Tek nesnede rustgen'in kazancı yok:** ekranda WebGL önde, açılış da daha hızlı değil. rustgen'in farkı nesne sayısı arttıkça çıkıyor.
Model depoda değil (CC BY 4.0 ve CC BY-NC 4.0): [glTF-Sample-Assets](https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/DamagedHelmet) içindeki `DamagedHelmet.glb`'yi `bench/models/` altına koy, sonra `node run.mjs rustgen:static:@DamagedHelmet:gunes:arka webgpu:static:@DamagedHelmet:gunes:arka --hizli --an=5 --shot=/tmp/x`.

**Küçük ve gölgesiz sahnede ekrana ulaşan kare elle ayarlı WebGL'de daha hızlı.** Tarayıcıda WebGPU tuvalini sunmak tek başına ~2 ms; WebGL'de ~1 ms. rustgen'in kendi payı bunun içinde 0,4 ms.

Okurken:
- v0.4–v0.6 tablolarında rustgen'in animasyon döngüsü de Rust'ta, three.js'inki JavaScript'te. Aynı JavaScript koduyla ölçülmüş hali v0.7 tablosundadır.
- 50 bin dönen nesnede sunum, iki tarafta da motordan ~3 kat uzun. Nedenini bulmadım; bu makineye ya da Xvfb'ye özgü olabilir.
- Tek makine, tek tarayıcı, 1–2 koşu; ölçerken başka uygulamalar açıktı.
- v0.1–v0.3'te verilen süreler farklı bir kuralla ölçülmüştü, bu tabloyla karşılaştırılamaz. `bench/results/v03-*` içindeki three.js WebGPU gölge süreleri eksik çizim içerebilir (`bench/deney/RAPOR.md`).

**Görüntü** three.js WebGPU ile eş: 28 deneme sahnesinde 2/255'i aşan piksel en çok %0,03 (500 karakter). Ortalama fark 26 sahnede ≤ 0,061/255; API sayfasının iki evresinde 0,55 ve 0,61, zeminde 1/255'lik yuvarlama farkı. Altı ton eğrisi üç sahnede ≤ 0,003/255.

![rustgen ile çizilmiş metal küreler](docs/gorsel/metal.png)

Eşlik: `bench/eslik.sh` 22 sahneyi JavaScript API'si ve three.js WebGPU ile çizip karşılaştırır.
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
bench/web/build.sh                            # wasm: js/pkg ve bench/web/pkg; çevrimdışı: RUSTGEN_OFFLINE=1
(cd bench/web && npm ci) && (cd js && npm ci && npm test)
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

## Ortam haritası
```rust
let map = scene.add_environment(EnvironmentMap::from_hdr(&std::fs::read("gokyuzu.hdr")?)?);
scene.environment = Some(Environment::new(map));                                  // aydınlatır
scene.backdrop = Some(Backdrop { blurriness: 0.3, ..Backdrop::new(map) });        // arka planda görünür
```
Radiance `.hdr` (RGBE) ya da `EnvironmentMap::from_fn` ile üretilmiş harita. Şiddet ve dönüş süzmeden değişir. Kenarı aygıtın doku sınırını (çoğu yerde 8192) aşan harita ortalaması alınarak küçültülür. Net arka plan, three.js gibi harita yüksekliği kadar kenarlı bir küp tutar: 2048×1024'te 50 MB, 8192×4096'da 805 MB. Karşılaştırma: `node run.mjs rustgen:static:@metal::arka webgpu:static:@metal::arka --hizli --shot=/tmp/x`.

## Ton eşleme
```rust
renderer.tone_mapping = ToneMapping::AcesFilmic;   // None, Linear, Reinhard, Cineon, AcesFilmic, AgX, Neutral
renderer.exposure = 1.2;
```
Parlak alanlar beyaza kırpılmak yerine yumuşakça sıkışır. Başta kapalı, three.js gibi; kapalıyken pozlama da uygulanmaz. İkisi her karede serbestçe değişir, hiçbir şey yeniden derlenmez. three.js `WebGPURenderer` gibi bütün görüntüye uygulanır: arka plan rengi ve gökyüzü dahil, `material.toneMapped` karşılığı yok. Karşılaştırma: `node run.mjs rustgen:static:@ton:::aces webgpu:static:@ton:::aces --hizli --shot=/tmp/x`.

![Aynı sahne: kapalı, ACES, AgX, Neutral](docs/gorsel/ton.png)

## Animasyon
```rust
let document = rustgen_gltf::Document::parse(&bytes, &mut |_| None)?;              // sonra `instantiate`; iskelet kendiliğinden bağlanır
let clip = Arc::new(Clip::new(&document.animations()[0].tracks)?);
let mut mixer = Mixer::new();
let bindings = clip.channels().iter().map(|&(node, channel)| mixer.bind(node, channel)).collect();
let walk = mixer.add_action(clip, bindings);                                       // `set_live` ile bağları aç
mixer.evaluate(&[Layer { action: walk, time, weight: 1.0, additive: false }]);     // birden çok katman karışır
mixer.apply(&mut scene, since, |node| loaded.nodes[node as usize]);
```
Doğrusal, basamaklı ve glTF kübik izler. Döngü, geçiş ve olaylar Rust tarafında çağırana kalır; JavaScript'te three.js'in `AnimationMixer`'ı hepsini verir.

## glTF
`rustgen_gltf::load_file("model.glb", &mut scene)`. GLB ve JSON, PNG/JPEG, beş PBR haritası, maske ve saydamlık, köşe rengi, iskelet, morph hedefleri, animasyon, nokta/yön ışığı, unlit, uv dönüşümü. Yok sayılan her özellik `Loaded::warnings`'e yazılır.
Deneme modelleri: `python3 -I bench/models/uret.py 500 2000`; karşılaştırma: `node run.mjs rustgen:static:@ozellik webgpu:static:@ozellik --shot=/tmp/x` ve `bench/fark.py`.

## Yok (henüz)
Özel ton eğrisi, malzeme başına ortam haritası, küp/EXR/KTX2 harita, VSM ve basit gölge süzgeci, basamaklı gölge, glTF'te renk ve teğet morph'u, Draco/meshopt/KTX2, spot ışık, WebGL2 yedeği. JavaScript tarafının eksikleri: [js/README.md](js/README.md). Dokular CPU belleğinde de kalır.

Tasarım: [docs/DESIGN.md](docs/DESIGN.md) (İngilizce). Lean ispatları: `.lean-algo/`. Gölgelendirme three.js'ten uyarlandı (MIT, `crates/rustgen-render/src/shaders/three-LICENSE`).
