# Handoff — Astra / rustgen-render: doku, saydamlık, kayıtlı çizim
Bu dosya tek kaynaktır; `astra-render.md` içindeki tasarım kuralları (GPU ayıklama, `first_instance` = 0, isteğe bağlı WebGPU özelliği yok, kare başına düğüm sayısıyla büyüyen CPU döngüsü yok) geçerliliğini korur. Sapma gerekiyorsa uygulama, raporda yaz.

- OWNS: `crates/rustgen-render/**`
- DOKUNMA: `crates/rustgen-core/**`, `crates/rustgen-gltf/**` (başka şerit), `crates/rustgen-web/**`, kök `Cargo.toml`, `bench/**`, `docs/**`, `.lean-algo/**`. git yok, ağ yok, yeni bağımlılık yok.
- `CARGO_TARGET_DIR=target/lane-render nice -n 15 cargo test -p rustgen-render --offline -j 6`; ayrıca `cargo check -p rustgen-render --lib --target wasm32-unknown-unknown --offline` ve `cargo clippy -p rustgen-render --all-targets --offline` temiz.
- Yeni çekirdek türleri: `rustgen-core/src/{texture,material,geometry}.rs`; `Scene::textures/texture_version/geometry_version`.
- Genel arayüz (`Renderer::new`, `render`, `read_visible_count`, `FrameStats`, `required_limits`) değişmez; `FrameStats`'a alan eklenebilir.

## 1. Dokular
- Bağlama sayısı azdır ve tarayıcıda bindless yok. Aynı (genişlik, yükseklik, srgb, mip sayısı) dokular bir **sayfada** toplanır: `texture_2d_array`, katman sınırı `max_texture_array_layers`; dolunca yeni sayfa. Yeniden boyutlandırma YOK.
- Malzemenin **doku kümesi** = beş haritanın (renk, pürüz-metal, normal, örtme, ışıma) sayfası + örnekleyicisi. Kümeler tekilleştirilir. Katman numaraları ve uv dönüşümleri `materials` tamponundadır; böylece aynı sayfalardaki farklı dokulu malzemeler aynı grupta çizilir.
- Grup anahtarı = (varyant, doku kümesi, GeometryId). Yerleşim yine tek geçiş + önek toplamıdır; karşılaştırmalı sıralama ve düğüm başına HashMap yok (malzeme başına anahtar önceden küçük tamsayıya çevrilir; (malzeme sınıfı, geometri) tablosu seyrekse çift başına bir kez hash kabul).
- Biçim: srgb → `Rgba8UnormSrgb`, değilse `Rgba8Unorm`. Mipmap: three.js r188 WebGPU yolu ile aynı (`src/renderers/webgpu/utils/WebGPUTexturePassUtils.js`, `WebGPUTextureUtils.js`; süzme ve sayı aynı olsun), GPU'da üretilir. `Sampler.mip == None` ise mipmap üretilmez.
- `texture_version` değişince yalnız içeriği değişen ya da büyüyen sayfalar yeniden kurulur.
- Dokusuz varyant shader'ı ve bağlamaları bugünkü kadar ucuz kalır: dokusuz sahnede doku örneklemesi ve ek köşe tamponu olmaz.

## 2. Malzeme
Referans: three.js r188 `MeshStandardMaterial` / `MeshBasicMaterial`, `bench/web/node_modules/three/src/nodes/**` ve `src/materials/nodes/**`; `examples/jsm/loaders/GLTFLoader.js`'in kurduğu ayarlar. Hatırdan yazma.
- `color_map` (rgb×color, a×opacity), `metal_rough_map` (G, B), `normal_map` + `normal_scale`, `occlusion_map` (R, `aoMapIntensity` gibi yalnız dolaylı ışık; r188'de speküler örtme varsa o da), `emissive_map`, `vertex_colors`, `flat_shading`, uv kümesi 0/1, uv dönüşümü.
- Normal haritası: `VertexExt.tangent` sıfır değilse köşe teğeti; sıfırsa three.js'in türevden teğet çatısı. **Teğet yoksa GLTFLoader `normalScale.y`'yi -1 ile çarpar**: glTF okuyucusu bunu `normal_scale`'e zaten yansıtır; sen çarpma, verilen değeri kullan.
- `ext` ayrı köşe tamponundadır (40 bayt), yalnız gereken varyantlarda bağlanır; ext'i boş geometriler için `Default` değerleri okunur.
- `Alpha::Mask(eşik)`: three.js `alphaTest` ile aynı koşulda `discard`.
- `Alpha::Blend`: opaklardan sonra, derinliğe yazmadan, three.js NormalBlending ile. `Side::Double` + Blend: three.js'in çift geçişi (`Renderer.js` `_renderTransparents`, `needsDoublePass`; önce arka sonra ön yüzler) aynı sırayla.
- Saydam sıra: `RenderList.js` / `Renderer.js` `_projectObject`'teki z tanımı ve `reversePainterSortStable` (eşitlikte ekleme sırası). m saydam düğüm için `Vec::sort` (kararlı, O(m log m)), tampon yeniden kullanılır, yalnız m>0 iken. Saydam düğüm listesi yalnız yapı değişince kurulur. CPU'da görünürlük testi `Frustum::intersects_sphere`. Ardışık aynı gruplar tek örnekli çizimde birleşir. Bunlar da `read_visible_count`'a dahildir.
- `opacity`, `Opaque`/`Mask`'ta çıktıyı etkilemez (three.js'te opak malzemenin alfası 1'dir).

## 3. Kayıtlı çizim (çok geometrili sahne)
Opak + mask çizimleri `RenderBundle`'a kaydet. Yalnız çizim listesi, boru hattı, bağlama grubu ya da ilgili tampon değişince yeniden kaydet. Kare başına CPU maliyeti grup sayısından bağımsız olsun: 5000 farklı geometrili durağan sahnede kare başına yalnız `execute_bundles`.
Ayıklama sonrası boş kalan gruplar `instance_count = 0` ile kalır.

## 4. Yapı güncellemesi
`geometry_version` değişmediyse düğüm ekleme/silme/gizlemede köşe, indeks ve küre verisi yeniden yüklenmez.

## Sınama
Eski testler aynen geçer; `tests/gpu.rs`'e ekle (GPU yoksa `panic!`, sessizce atlama):
(a) 4 renkli 2×2 doku + Nearest: dört köşenin rengi ve yönü (uv(0,0) = ilk piksel); (b) sRGB ile doğrusal dokunun farklı okunması; (c) aynı boyutta 100 farklı doku → 1 çizim; iki farklı boyut → 2 çizim; (d) mask atma; (e) üst üste iki saydam düzlem, ekleme sırası ne olursa olsun aynı ve beklenen renk; çift yüzlü saydam; (f) teğetli ve teğetsiz normal haritası beklenen yöne döner; (g) uv1 ve uv dönüşümü; (h) örtme yalnız dolaylı ışığı kısar; (i) düğüm eklenince geometri yeniden yüklenmez (`uploaded_bytes` ile); (j) sonradan doku eklenince eskiler bozulmaz; (k) mip: uzaktaki dama tahtası ortalama griye yaklaşır; (l) 2000 farklı geometri doğru çizilir, `read_visible_count` CPU ile aynı.
Kum havuzunda gerçek GPU görünmüyorsa SwiftShader kullan ve bunu yaz.

## Kabul ve teslim
Denetimler temiz, `todo!()` ve sahte uygulama yok. Kısa rapor: ne yaptın, neyi gerçekten çalıştırdın, neyi çalıştıramadın, sapmalar.
