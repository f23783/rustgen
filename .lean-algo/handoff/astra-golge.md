# Handoff — Astra / rustgen-render: gölge haritaları
Bu dosya tek kaynaktır. `astra-render.md` ve `astra-render-doku.md` içindeki tasarım kuralları geçerliliğini korur: GPU ayıklama, `first_instance` = 0, isteğe bağlı WebGPU özelliği yok, kare başına düğüm sayısıyla büyüyen CPU döngüsü yok, `RenderBundle`. Sapma gerekiyorsa uygula ve raporda yaz.

**Kural:** Aşağıda three.js davranışını özetleyen her madde bir yön göstermedir. Yazmadan önce adı geçen kaynak satırını oku; madde ile kaynak çelişirse **kaynak geçerlidir**, farkı raporda yaz.

- OWNS: `crates/rustgen-render/**`
- DOKUNMA: `crates/rustgen-core/**`, `crates/rustgen-gltf/**`, `crates/rustgen-web/**` (başkası aynı anda düzenliyor), kök `Cargo.toml`, `bench/**`, `docs/**`, `.lean-algo/**`. git yok, ağ yok, yeni bağımlılık yok.
- Sınama: `CARGO_TARGET_DIR=target/lane-golge nice -n 15 cargo test -p rustgen-render --offline -j 6`; ayrıca `cargo check -p rustgen-render --lib --target wasm32-unknown-unknown --offline`, `cargo clippy -p rustgen-render --all-targets --offline` ve `cargo fmt -p rustgen-render --check` temiz.
- Genel arayüz (`Renderer::new`, `render`, `read_visible_count`, `required_limits`) değişmez. `read_visible_count` yalnız ana kamerayı sayar. `FrameStats`'a şunlar eklenir: `shadow_views: u32` (bu karede yeniden çizilen gölge görünümü sayısı), `shadow_draws: u32` (bir görünümdeki gölge çizimi grubu sayısı). `draw_calls` anlamı değişmez.

## Çekirdekte hazır olan (oku: `rustgen-core/src/shadow.rs`, `scene.rs`)
- `Light::Directional{.., shadow: Option<Shadow>}`, `Light::Point{.., shadow: Option<Shadow>}`; `Light::shadow()`, `Light::shadow_views(&mut Vec<ShadowView>)` (yönlü 1, nokta 6 görünüm; view, projection, frustum).
- `MeshRef.flags`: `CAST` (1), `RECEIVE` (2). `Scene::set_shadow` `structure_version`'ı artırır. `common.wgsl` içindeki alan adı `flags` yapıldı.

## 1. Gölge geçişi
Referans: `bench/web/node_modules/three/src/nodes/lighting/{ShadowNode,ShadowBaseNode,PointShadowNode,ShadowFilterNode}.js`, `src/renderers/common/Renderer.js` (`_getShadowNodes`, `renderObject` içindeki `isShadowPassMaterial`, `_shadowSide`), `src/materials/nodes/NodeMaterial.js` (alfa testi).
- Harita: `Depth24Plus` (three.js `DepthTexture` varsayılanı), 1.0'a temizlenir, karşılaştırma malzemenin olağan derinlik karşılaştırması (`Less`/`LessEqual`: three.js `depthFunc` varsayılanına bak), renk hedefi yok, derinlik eğimi (bias state) yok.
- Yüz: `Side::Front` malzeme gölge haritasına **arka yüzleriyle** çizilir; `Side::Double` iki yüzüyle.
- Düşüren: `flags & CAST`, görünür, geometrisi olan her düğüm. `Alpha::Blend` düğümler de düşürür ve bütün yüzeyleriyle (opaklık ve doku alfası etkisiz). `Alpha::Mask`: yalnız renk dokusunun alfası eşikle sınanır; `opacity` ve köşe rengi katılmaz (üst malzeme bunları taşımaz). Renk dokusu yoksa alfa 1'dir.
- Gölge grubu anahtarı yalnız gölge için gerekeni içerir: (çift yüz mü, maskeli dokuluysa doku kümesi + uv bilgisi, GeometryId). Dokusuz opak malzemeler renk/varyant farkı ne olursa olsun tek grupta birleşir: 4 geometri × 8 malzemelik sahnede 4 gölge çizimi. Gruplama var olan `Layout::group` ile yapılır (gerekirse genelleştir, kopyalama).
- Ayıklama GPU'da, her **kirli** görünüm için bir dispatch: n küre sınaması. Görünümler tek `visible` ve `indirect` tamponunu dilimlerle paylaşır: v. görünümün dizini `v*M + base g + j`, M = düşüren düğüm sayısı (ispat: `LeanAlgo/Shadow.lean`: `in_bounds`, `views_disjoint`, `cull_cost`). Dinamik ofset hizasını (`min_uniform_buffer_offset_alignment`, `min_storage_buffer_offset_alignment`) gözet.
- Her görünümün çizimi `RenderBundle`'da kayıtlıdır; yalnız gölge grupları, kaynaklar ya da görünüm düzeni değişince yeniden kaydedilir.

## 2. Önbellek: durağan sahnede gölge bedava
Bir görünüm yalnız şunlardan biri değişince yeniden ayıklanıp çizilir: `world_version`, `structure_version`, `geometry_version`, malzemelerin/dokuların gölgeyi etkileyebilen durumu, o görünümün matrisleri, haritanın kendisi. Ana kameranın, ışık renginin, `bias`/`radius`/`intensity` değerlerinin değişmesi haritayı yeniden çizdirmez. Birden çok ışıkta yalnız matrisi değişenin görünümleri çizilir. Başka sahneye geçişte (`SceneCache::sync` içindeki `fresh`) hepsi kirlenir. Yanlış önbellek yanlış görüntüdür: emin olmadığın durumda kirli say.

## 3. Örnekleme (standard malzemeler)
Referans: `ShadowFilterNode.js` (`PCFShadowFilter`), `PointShadowNode.js` (`PointShadowFilter`, `pointShadowFilter`, `getPointShadowDepthFn`), `nodes/utils/PostProcessingUtils.js` (IGN, Vogel), `nodes/accessors/CubeTextureNode.js` `setupUV` (yönün x'i ters), `nodes/accessors/Normal.js` (`normalWorld`), `ShadowNode.js` (`setupShadowCoord`, `setupShadowFilter`, `intensity`).
- Varsayılan `PCFShadowMap`: 5 Vogel örneği, doğrusal karşılaştırmalı örnekleyici (`LessEqual`), ClampToEdge. Başka süzgeç yok.
- Gölge konumu = dünya konumu + `normalWorld * normal_bias`; `normalWorld` gölgelemede kullanılan son normaldir (yüz yönü ve normal haritası dahil).
- Çarpan yalnız o ışığın doğrudan rengine uygulanır; ortam ve ışıma etkilenmez. `RECEIVE` biti olmayan düğüm gölge almaz: biti `material` düz değişkeninin üst bitinde taşı, ek değişken açma.
- `nl <= 0` ise gölge örneklenmez. Düzensiz denetim akışında `textureSampleCompareLevel` kullan (haritada tek mip var, sonuç aynı).
- Saydam düğümler de gölge alır.
- `Shading::Basic` gölge almaz ama düşürebilir.
- Yönlü ışıklar tek `texture_depth_2d_array`'de; katman kenarı en büyük `map_size`. Küçük haritalı ışık kendi katmanının sol üst `map_size` karesine çizilir; uv ölçeklenir ve kendi karesinin yarım piksel içine kenetlenir (ClampToEdge ile aynı sonuç). Nokta ışıkları tek `texture_depth_cube_array`'de; kenar en büyüğüdür, küçük `map_size` isteyen ışık da o kenarla çizilir ve PCF adımı gerçek kenardan hesaplanır (belgele). `map_size` aygıtın doku sınırına kenetlenir.
- Dünya konumu gerekir: gölgeli varyantta köşe çıktısı olarak geçir.
- **Gölgesiz sahne bugünkü kadar ucuz kalır**: hiçbir ışıkta gölge yoksa varyantlar, köşe değişkenleri ve shader yolu değişmez (override sabiti ya da ayrı giriş); bağlama yerleri için 1×1 boş dokular kabul. Gölgeli ışık var ama hiçbir düğüm gölge almıyorsa da doğru çalışır.
- WebGPU varsayılan sınırları: parça aşamasında 16 doku, 16 örnekleyici, 8 depolama tamponu.

## Sınama (`tests/`'e ekle; GPU yoksa `panic!`, sessizce atlama)
(a) Yönlü ışık: zemin + havada küp; gölgede kalan nokta yalnız ortam rengi, dışarıdaki nokta tam ışık; CPU'da hesapladığın gölge izinin içi/dışı en az 30 noktada doğrulanır (kenara 3 harita pikselinden yakın noktalar hariç). (b) Nokta ışığı: altı yönde de duvar + engel; her yüzde gölge doğru yerde, ayna görüntüsü değil (engeli yüz ekseninden iki eksende kaydır). (c) CAST/RECEIVE dört birleşimi. (d) Blend düğüm tam gölge, Mask düğüm delikli gölge düşürür. (e) Tek yüzlü düzlem ve çift yüzlü düzlem. (f) Önbellek: durağan ikinci karede `shadow_views == 0`; yalnız kamera/ışık rengi/bias değişince 0; düğüm, ışık yönü, görünürlük, CAST biti, maske eşiği değişince >0 **ve görüntü baştan kurulan çiziciyle bayt bayt aynı**. İki ışıkta biri değişince yalnız onunki. (g) `scene.update()` iki çizim arasında iki kez çağrılınca gölge güncel. (h) Farklı `map_size`'lı iki yönlü ışık, tek başlarına çizildikleri görüntülerle uyuşur. (i) 4 geometri × 8 malzeme → `shadow_draws == 4`. (j) Gölge kamerasının dışındaki düğüm harita dışında kalır, gölge alanı dışındaki yüzey tam aydınlıktır. (k) `intensity`, `radius` etkisi. (l) 2000 geometrili durağan gölgeli sahnede ikinci karede yeni kayıt ve yükleme yok. (m) Işık ekleme/çıkarma, gölgeyi sonradan açma/kapama, `map_size` değiştirme.
Eski testler aynen geçer. Kum havuzunda gerçek GPU görünmüyorsa SwiftShader kullan ve bunu yaz.

## Kabul ve teslim
Denetimler temiz, `todo!()` ve sahte uygulama yok. Atlas üç denetim yapacak: testler gerçek kartta, three.js r188 WebGPU ile piksel karşılaştırması (hedef ortalama fark < 0,1/255), hız ölçümü. Kısa rapor `crates/rustgen-render/RAPOR-GOLGE.md`: ne yaptın, neyi gerçekten çalıştırdın, neyi çalıştıramadın, sapmalar ve bu sözleşme ile kaynak arasında bulduğun çelişkiler.
