# Handoff — Astra / rustgen-gltf
Bu dosya tek kaynaktır. Sapma gerekiyorsa uygulama, raporda yaz.

`crates/rustgen-gltf/src/lib.rs` iskeletindeki `todo!()`ları doldur. **Genel imzalar sabit.** Modüllere bölebilirsin.
- OWNS: `crates/rustgen-gltf/**`
- DOKUNMA: diğer bütün crate'ler (`rustgen-render`'da başka şerit çalışıyor), kök `Cargo.toml`, `bench/**`, `docs/**`, `.lean-algo/**`. git yok, ağ yok. Bağımlılıklar `Cargo.toml`'dakiler (`gltf` 1.4.1, `image`, `base64`); başkasını ekleme. API'yi `~/.cargo/registry/src/*/gltf-1.4.1`'den oku.
- `CARGO_TARGET_DIR=target/lane-gltf nice -n 15 cargo test -p rustgen-gltf --offline -j 6`; clippy temiz; `cargo check -p rustgen-gltf --no-default-features` ve `--target wasm32-unknown-unknown` geçer.

## Davranış ölçütü
`bench/web/node_modules/three/examples/jsm/loaders/GLTFLoader.js` (r188). Aynı dosyada aynı sahneyi kurmalı; hatırdan yazma, kaynağı oku.
- GLB ve JSON; tampon ve görüntü: GLB parçası, veri URI'si, dış dosya (`resolve`, yüzde kodlu ad çözülür). `load_file` dış dosyayı yalnız modelin klasörü altında açar (`..` ve mutlak yol reddedilir).
- Erişimciler: sparse, normalized, bütün bileşen türleri, araya serpiştirilmiş (stride) veri. Bozuk dosyada panik YOK: sınır dışı erişimci, indeks, döngülü düğüm ağacı, eksik tampon → `Error::Invalid`. Dosyadaki sayılara güvenip büyük bellek ayırma.
- Etkin sahne: `scene`, yoksa ilk sahne. Düğüm TRS ya da `matrix` (Affine ayrıştırma). Aynı primitive+malzeme birden çok düğümde kullanılıyorsa geometri ve malzeme **bir kez** eklenir (birleşik çizim buna dayanıyor). Çok primitive'li mesh → düğüm altında çocuk mesh'ler.
- Primitive: üçgen, şerit, yelpaze üçgen listesine çevrilir; indekssizse indeks üret. Nokta/çizgi: atla + uyarı. Normal yoksa three.js gibi düz gölgeleme (`flat_shading`).
- Köşe: uv0, uv1, teğet, COLOR_0 (three.js'in renk uzayı davranışıyla) → `VertexExt` yalnız gerektiğinde. Morph ve skin: yok say + uyarı (skin'li mesh bağlama duruşunda).
- Malzeme: pbrMetallicRoughness çarpanları ve haritaları, normal (scale), örtme (strength, R), ışıma (+ KHR_materials_emissive_strength), `doubleSided`, alphaMode/cutoff → `Alpha`, KHR_materials_unlit → `Shading::Basic`, KHR_texture_transform (uv kümesi değiştirme dahil; matris three.js `Matrix3.setUvTransform` ile aynı sonuç). Malzemesiz primitive: glTF varsayılanı (GLTFLoader'daki varsayılan malzeme).
- **Teğet yoksa three.js `normalScale.y *= -1` yapar** (`assignFinalMaterial`): aynı glTF malzemesi teğetli ve teğetsiz primitive'lerde kullanılırsa iki ayrı `Material` oluştur ve `normal_scale` farkını buraya yansıt. Köşe rengi ve düz gölgeleme farkı için de aynı şekilde.
- Doku: (görüntü, örnekleyici, srgb) üçlüsü başına bir `Texture`; aynı görüntünün pikseli `Arc` ile paylaşılır. Renk ve ışıma srgb, diğerleri doğrusal. Örnekleyici: `WEBGL_FILTERS`/`WEBGL_WRAPPINGS` ve `generateMipmaps` kuralıyla aynı.
- Işık (KHR_lights_punctual): point, directional → `Light` (birimler GLTFLoader ile aynı; konum/yön düğümün dünya dönüşümünden). Spot: uyarı. Kamera: perspektif → dünya konumuyla `cameras`; ortografik: uyarı.
- `extensionsRequired` içinde desteklenmeyen → `Error::Unsupported` (Draco, meshopt, basisu, transmission…); `extensionsUsed` içinde desteklenmeyen → uyarı. Animasyon varsa uyarı.
- `gltf` crate'inin doğrulaması bilinmeyen zorunlu eklentide başka hata verirse bunu `Unsupported`'a çevir.
- Hata olursa sahne değişmez (önce doğrula, sonra ekle).

## Sınama
Küçük glTF/GLB'leri test içinde kodla üret. En az: GLB ve JSON+veri URI eşdeğer; dış dosya ve `..` reddi; sparse + stride + normalized; şerit/yelpaze; paylaşılan geometri tek kez; `matrix` düğümü ve iç içe dönüşüm; teğetli/teğetsiz çift malzeme; uv dönüşümü (döndürme+kaydırma+ölçek beklenen noktaya); örnekleyici eşlemesi; mask/blend/doubleSided/unlit; ışık ve kamera dünya konumu; zorunlu bilinmeyen eklenti; bozuk girdiler (kesik GLB, sınır dışı indeks, döngü) → hata, panik yok; sabit tohumla geçerli bir GLB'nin 3000 rastgele bayt bozulması → hiç panik yok ve 20 saniyenin altında; hata sonrası sahne sayıları aynı.

## Teslim
Kısa rapor: ne yaptın, hangi testler geçti (gerçek çıktı), three.js'ten bilinen sapmalar.
