# Handoff — Astra / rustgen-render: ortam haritası
Bu dosya tek kaynaktır. Önceki `astra-*.md` dosyalarındaki tasarım kuralları geçerlidir (isteğe bağlı WebGPU özelliği yok, kare başına düğüm sayısıyla büyüyen CPU döngüsü yok, `RenderBundle`, özellik kullanılmıyorsa bedeli yok). Sapma gerekiyorsa uygula ve raporda yaz.

**Kural:** three.js r188 davranışını özetleyen her madde yön göstermedir. Yazmadan önce adı geçen kaynağı oku (`bench/web/node_modules/three/src/...`); madde ile kaynak çelişirse **kaynak geçerlidir**, farkı raporda yaz.

- OWNS: `crates/rustgen-render/**`
- DOKUNMA: diğer crate'ler (`rustgen-core/src/hdr.rs` başka şeritte yazılıyor), kök `Cargo.toml`, `bench/**`, `docs/**`, `.github/**`, `.lean-algo/**`. git yok, ağ yok, yeni bağımlılık yok.
- Sınama: `CARGO_TARGET_DIR=target/lane-ortam nice -n 15 cargo test -p rustgen-render --offline -j 6`; `cargo check -p rustgen-render --lib --target wasm32-unknown-unknown --offline`; `cargo clippy -p rustgen-render --all-targets --offline -- -D warnings`; `cargo fmt -p rustgen-render --check`.
- Genel arayüz değişmez. `FrameStats`'a `environment_filtered: bool` eklenir (bu karede harita süzüldü mü).

## Çekirdekte hazır olan (`rustgen-core/src/environment.rs`, `scene.rs`)
`EnvironmentMap{width,height,texels: Arc<[[u16;4]]>}` (eşdikdörtgen, doğrusal, f16, ilk satır +Y), `Scene::environments()` (yalnız eklenir), `Scene::environment: Option<Environment{map,intensity,rotation}>`, `Scene::backdrop: Option<Backdrop{map,intensity,rotation,blurriness}>`. Sahne kimliği: `Scene::id()`.

## 1. Süzme (harita başına bir kez)
Kaynak: `renderers/common/extras/{PMREMGenerator,CubeMapGenerator}.js`, `nodes/pmrem/PMREMUtils.js`, `nodes/utils/EquirectUV.js`, `cameras/CubeCamera.js` (WebGPU yüz yönleri), `renderers/webgpu/utils/WebGPUTexturePassUtils.js` (mip üretimi), `examples/jsm/loaders/HDRLoader.js` (doku ayarları: süzgeç, `flipY`).
- Eşdikdörtgen → kaynak küp (`Rgba16Float`, kenar `max(256, 2^⌊log2(genişlik/4)⌋)`, tam mip zinciri; dört alt piksel örneği), sonra PMREM küpü (mip sayısı `log2(kenar) - 3 + 1`): keskin mipler GGX (256 örnek), son üçü tümlev. `lodToRoughness`, `lodBias`, örnek sırası ve teğet çatısı aynen.
- Yüz yönleri ile örneklemedeki x terslemesi (`CubeTextureNode.setupUV`) birlikte tutarlı olmalı: sonuç dokusu three.js'inkiyle aynı yöne aynı rengi vermeli.
- Eşdikdörtgen dokuda boylam dikişi: kaynaktaki sarma ve süzgeç ayarını aynen uygula.
- Tek mip içindeki okuma/yazma aynı dokunun farklı mip görünümleriyledir; WebGPU kullanım kuralına uy. Uniform'lar için geçiş başına ayrı dilim; aynı tampona gönderim öncesi üst üste `write_buffer` YAPMA (hepsi son değeri görür).
- Süzme bir kez yapılır; `environment`/`backdrop` alanının yalnız `intensity`, `rotation`, `blurriness` değişimi yeniden süzmez. Aynı haritayı ikisi kullanırsa küpler paylaşılır. Kaynak küp gerekmiyorsa bırakılır (`destroy`). Kullanılmayan harita için iş yok. `Scene::id()` değişince önbellek geçersizdir. İki harita arasında gidip gelmek her karede yeniden süzmemeli; sınırsız büyüme de olmamalı (gerekçeni yaz).

## 2. Aydınlatma (yalnız `Shading::Standard`)
Kaynak: `nodes/lighting/EnvironmentNode.js`, `nodes/pmrem/PMREMNode.js`, `nodes/functions/PhysicalLightingModel.js` (`indirectDiffuse`, `indirectSpecular`, `ambientOcclusion`), `nodes/accessors/MaterialProperties.js` (`materialEnvIntensity`, `materialEnvRotation`), `nodes/accessors/Position.js` (`positionViewDirection`), `transformDirection`.
- `radiance` ve `irradiance` bugünkü ortam ışığına EKLENİR (AmbientLight de ikisini besliyor); denklemin geri kalanı ortaktır. Örtme haritası ortam ışığına da uygulanır.
- `roughness` = bugün gölgelemede kullanılan son değer (geometri pürüzü dahil); hangi değerin kullanıldığını kaynaktan doğrula.
- Normal = gölgelemede kullanılan son normal (normal haritası, yüz yönü, düz gölgeleme dahil).
- Dönüş matrisi kaynakta devrik (`transpose`) uygulanır; `Quat` için eşdeğerini yaz ve yönü sınamayla kanıtla.
- Özellik anahtarı: ortam yokken shader, bağlama düzeni ve hız BUGÜNKÜYLE aynı. Gölge ve ortam bağımsız: dört birleşimin hepsi çalışır. `// @shadow ` satır seçme yöntemini genelleştir; boru hattı kümelerini kopyalamadan çoğalt.
- Kümeli yol, örnekli yol ve saydamlar aynı aydınlatmayı alır (`Never` ile `Always` bayt bayt aynı kalmalı).

## 3. Arka plan
Kaynak: `renderers/common/Background.js`, `renderers/common/nodes/NodeManager.js` (`updateBackground`), `nodes/utils/CubeMapNode.js` (`CubeRenderTarget(image.height)`, `fromEquirectangularTexture`), bulanıkken `renderers/common/extras/BackgroundBlurGenerator.js` ve onu kullanan düğüm (`backgroundBlur`; `src/nodes` içinde ara), `nodes/accessors/SceneProperties.js`.
- Üç.js'in çizdiği küre (`SphereGeometry(1, 32, 32)`, enterpolasyonlu normal) ile aynı yön hesabı kullanılır ki pikseller tutsun; çekirdekteki `Geometry::sphere` aynı köşeleri üretir.
- Opaklardan SONRA, saydamlardan ÖNCE, uzak düzlemde (`z = w`), derinlik yazmadan, `LessEqual` ile çizilir: kapanan pikselde piksel işi olmaz. Doğrusal/sRGB çıktı yolu (`encode_srgb`, RGBA16F hedef) nesnelerle aynı.
- `backdrop` yalnız arka planı etkiler; aydınlatmaz. `background` rengi `backdrop` doluyken görünmez.

## Sınama (GPU yoksa `panic!`)
(a) Tek renk harita: pürüzsüz ve pürüzlü metal küre her yerde haritanın rengi × yansıtma; CPU beklentisi. (b) Altı yönü altı renk olan harita: düz ayna düzlemler doğru yönü yansıtır, ayna görüntüsü/ters yüz yok; arka plan aynı yönde aynı renk. (c) `rotation` 90° (üç eksen) beklenen yöne döner, aydınlatma ile arka plan aynı yöne döner. (d) Pürüz arttıkça yansıma bulanıklaşır; PMREM miplerinin ortalaması kaynak ortalamasına yakın (enerji korunur). (e) Çok parlak küçük güneş (1000×) `inf`/NaN üretmez. (f) Dört gölge × ortam birleşimi; ortam sonradan açılıp kapanınca görüntü baştan kurulan çiziciyle aynı. (g) İkinci karede `environment_filtered == false`, yükleme 0, yeni kayıt yok; şiddet/dönüş değişince de süzme yok. (h) `Never`/`Always` ortamla bayt bayt aynı. (i) Basic etkilenmez, örtme haritası ortam ışığını kısar, saydamlar yansıtır. (j) Boylam dikişinde görünür çizgi yok. (k) Harita değişimi, iki harita arasında geçiş, sahne değişimi. (l) 1×1, 2×1, kare olmayan ve 4096×2048 harita. (m) Arka plan nesnenin önüne geçmez, saydamın arkasında görünür, kamera ötelenince kaymaz. (n) Bağlama sınırları (16 doku/16 örnekleyici/8 depolama) Naga sınamasında.
Eski testler aynen geçer. Kum havuzunda gerçek GPU görünmezse SwiftShader kullan (`VK_ICD_FILENAMES=/usr/lib/chromium/vk_swiftshader_icd.json`) ve yaz. Yazılım sürücüsünde süzme yavaştır; sınamalarda küçük harita kullan ama kenar alt sınırını (256) değiştirme.

## Kabul ve teslim
Denetimler temiz, `todo!()` ve sahte uygulama yok. Atlas gerçek kartta three.js r188 WebGPU ile piksel karşılaştırması yapacak (hedef ortalama fark < 0,1/255). Rapor `crates/rustgen-render/RAPOR-ORTAM.md`: ne yaptın, neyi koştun, neyi koşamadın, sapmalar, sözleşme ile kaynak arasındaki çelişkiler. Kota biterse ağacı derlenir bırak ve kalanı yaz.
