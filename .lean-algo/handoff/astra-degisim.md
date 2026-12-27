# Devir: değişebilen kaynaklar ve toplu sahne işlemleri (rustgen v0.7)
JavaScript API'si three.js gibi davranacak: geometri/doku içeriği değişir, bırakılır, meshin geometrisi değişir; bir karede binlerce düğüm silinir ya da taşınır. Çekirdek bugün yalnız ekliyor ve her silmede O(n) geziyor.

## Sahip olduğun dosyalar
`crates/rustgen-core/src/scene.rs`, `scene/tests.rs`, `crates/rustgen-render/src/**`, `crates/rustgen-render/tests/**`. `crates/rustgen-gltf` içinde yalnız derlemeyi düzelten en küçük değişiklik.
**Dokunma:** `crates/rustgen-web`, `js/`, `bench/`, `docs/`, `README.md`, `.lean-algo/`, git (commit yok). Onları aynı anda Atlas yazıyor.

## Çekirdek sözleşmesi (`Scene`), imzalar kesin
```rust
geometries: Vec<Arc<Geometry>>
pub fn geometries(&self) -> &[Arc<Geometry>]
pub fn add_geometry(&mut self, g: impl Into<Arc<Geometry>>) -> GeometryId
/// İçeriği değiştirir; numara aynı kalır. geometry_version ve structure_version artar.
pub fn set_geometry(&mut self, id: GeometryId, g: impl Into<Arc<Geometry>>)
/// İçeriği değiştirir; boyut, sRGB ve örnekleyici de değişebilir. texture_version artar.
pub fn set_texture(&mut self, id: TextureId, t: Texture)
/// Düğümün geometrisini ve malzemesini değiştirir (grup yapmak için NONE, NONE). Aynıysa sürüm artmaz.
pub fn set_mesh(&mut self, id: NodeId, g: GeometryId, m: MaterialId) -> Result<(), SceneError>
/// Verilen düğümleri alt ağaçlarıyla tek geçişte siler. `removed`: silinen her düğüm için bir kez.
/// Biri ötekinin altında olabilir, aynı düğüm iki kez verilebilir. Geçersiz tutamaçta hata döner ve hiçbir şey değişmez.
pub fn remove_many(&mut self, ids: &[NodeId], removed: impl FnMut(NodeId)) -> Result<usize, SceneError>
/// Hepsini birden uygular: yalnız SON durum döngüsüz olmalı (ara adımlar döngülü olabilir: A'nın altındaki B, A'nın ebeveyni olabilir).
/// Aynı düğüm birden çok verilirse sonuncusu geçerlidir. Hatada (StaleNode, Cycle) hiçbir şey değişmez.
pub fn set_parents(&mut self, moves: &[(NodeId, Option<NodeId>)]) -> Result<(), SceneError>
```
- `remove` ve `set_parent` bunların tek elemanlı hali olsun; eski ikinci kopya kalmasın.
- `set_visible` O(1) olsun: yalnız bayrak + structure_version; ata görünürlüğü `update()` içinde bir kez yayılır (dönüşüm kirli olmasa da). Mesh_refs'in ancak `update` sonrası doğru olduğunu belgeye yaz. `UpdateStats::recomputed` yalnız dünya matrislerini saymaya devam eder.
- `set_mesh` ve `set_geometry` geçersiz geometri/malzeme numarasını denetlemez (add_mesh gibi).
- `ranges`/`dirty`/`dirty_count` değişmezleri korunur: silme/sıralama sonrası eski aralık kalmaz.

## Algoritma ve maliyet (`LeanAlgo/Batch.lean`, birim: düğüm ziyareti)
- Silme: tek ileri geçiş, `ölü[i] = kök[i] || ölü[ebeveyn[i]]` + sıkıştırma. Maliyet tam n, k'dan bağımsız.
- Ebeveyn: yeni ebeveynleri yaz; bütün sıralar hâlâ ebeveyn < çocuk ise sıralama yok. Değilse derinlikleri bellekli yürüyüşle bul (bilinen derinliğe ya da köke kadar çık, yolu geri yazarak in; her düğüm bir kez açılır, toplam ≤ n), döngüyü aynı yürüyüşte yakala, sonra mevcut kararlı sayma sıralaması. Özyineleme yok (yığın taşar).
- Yasak: düğüm başına ayırma, HashMap/HashSet, k kez tam geçiş, `ids.contains`.

## Çizici
- `set_geometry`: `cluster.rs` kümeleri geometri numarasıyla önbellekliyor ("Append-only"). Değişen geometrinin kümeleri, `ext` kopyaları, `geometry_draws`, gölge tarafı ve transparan yol bayat kalmamalı. Değişen numarayı `Arc::ptr_eq` ile bul (eski Arc'ı sakla; adres yeniden kullanılamaz). Yalnız değişen kümeleri yeniden kurmak karmaşıksa geometri değişince küme önbelleğini tümden sıfırla; geometri *eklenince* sıfırlama.
- Boş geometri (0 köşe, 0 indeks) geçerlidir: JS bırakılan numarayı bununla doldurup sonra yeniden kullanır.
- `set_texture`: aynı biçimdeyse (genişlik, yükseklik, sRGB, mip) yalnız o katmanı ve mip'lerini yaz; sayfa yeniden oluşmasın. Biçim ya da örnekleyici değiştiyse yeni yere taşı, eski katmanı serbest bırak, sonraki doku orayı kullansın. Bütün katmanları boşalan sayfanın GPU dokusu bırakılsın (onu tutan bağlama grupları da). Konumu değişen doku varsa malzemeler o karede yeniden paketlenmeli ve gerekiyorsa bundle yeniden kaydedilmeli. Değişen dokuyu `Arc::ptr_eq(rgba)` + biçim + örnekleyici ile bul.
- Var olan davranış ve hız korunmalı: hiçbir şey değişmeyen karede yeni O(n) iş ya da ayırma yok.

## Testler (önce başarısız olduğunu gör)
Çekirdek: `remove_many` ve `set_parents` için rastgele ağaçlarda saf bir modele karşı karşılaştırma (tek tohum, birkaç yüz tur): ebeveyn sırası, dünya matrisleri, görünürlük, tutamaç geçerliliği, bayraklar. A/B yer değiştirme (yukarıdaki ara döngü) ve gerçek döngü. 100 bin derin zincir yığın taşırmadan geçer. `set_visible` + update.
Çizici (`tests/`, var olan yardımcılarla): geometri değişince piksel değişir, hem örnekli hem `Clustering::Always` yolunda; ext'li (köşe renkli) geometri değişimi; gölgeli sahnede değişim; doku içeriği aynı biçimde değişir; başka boyuta değişir; 64 kez yer değiştiren doku sayfa/katman sızdırmaz; `set_mesh` malzeme değiştirir.

## Kabul
`cargo test -p rustgen-core -p rustgen-gltf -p rustgen-render`, `cargo clippy -p rustgen-core -p rustgen-gltf -p rustgen-render --all-targets -- -D warnings`, `cargo fmt --all --check` temiz. GPU görünmüyorsa çizici testlerini derle, "koşulmadı" diye yaz; Atlas koşar. `target/` ortak: `CARGO_TARGET_DIR=target/astra nice -n 15 cargo ... -j 6`.
Kod kısa ve düz kalsın; yorum yalnız neden gerektiğinde. Raporda: değişen dosyalar, koşulan komutların sonucu, bilinen eksikler. Başaramadığını açıkça yaz.
