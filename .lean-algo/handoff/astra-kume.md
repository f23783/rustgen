# Handoff — Astra / rustgen-render: kümeli çizim (V3s)
Bu dosya tek kaynaktır. `astra-render.md`, `astra-render-doku.md`, `astra-golge.md` tasarım kuralları geçerlidir. Gerekçe ve ölçümler: `bench/deney/RAPOR.md`; çalışan JS/WGSL örneği: `bench/deney/{shader,deney}.js` içindeki V3s. Örnekle bu dosya çelişirse bu dosya geçerlidir; sapma gerekiyorsa uygula ve raporda yaz.

**Sorun:** her farklı geometri, her görünümde ayrı `draw_indexed_indirect`. 2000 geometri × 7 görünüm = 14.000 çizim ve süre tarayıcının GPU sürecinin CPU'sunda geçiyor (çizim başına ~0,17 µs). **Hedef:** az örnekli küçük geometriler sınıf başına TEK dolaylı çizimle çizilsin; çok örnekliler bugünkü yolda kalsın; görüntü bit bit aynı olsun.

- OWNS: `crates/rustgen-render/**`. `src/cluster.rs` Opus tarafından yazıldı ve testli: önce oku, kullan; gerekiyorsa değiştir ve raporda yaz.
- DOKUNMA: diğer crate'ler, kök `Cargo.toml`, `bench/**`, `docs/**`, `.github/**`, `.lean-algo/**`. git yok, ağ yok, yeni bağımlılık yok.
- Sınama: `CARGO_TARGET_DIR=target/lane-kume nice -n 15 cargo test -p rustgen-render --offline -j 6`; `cargo check -p rustgen-render --lib --target wasm32-unknown-unknown --offline`; `cargo clippy -p rustgen-render --all-targets --offline -- -D warnings`; `cargo fmt -p rustgen-render --check`.
- Genel arayüz değişmez; tek ekleme: `pub enum Clustering { Auto, Never, Always }` ve `Renderer::set_clustering(&mut self, _)` (varsayılan `Auto`; değişince her şey yeniden gruplanır). `Always` = seçim eşiği yok; saydamlar dışında her şey küme yolunda. Test ve ölçüm için.

## Tasarım
1. **Seçim** (`cluster::select`): yalnız yeniden gruplamada, ana görünüm ve gölge için ayrı. Seçilen grubun düğümleri `node_batch`'te `NONE` olur ve `Layout`'un çizim/taban dizilerine girmez; geri kalan gruplar için bugünkü yol aynen işler.
2. **Sınıf** = ana görünümde (varyant, doku kümesi), gölgede (yüz, maske kümesi + uv akışı). Geometri anahtarda yoktur.
3. **Tamponlar:** `items` (geometriye göre sıralı), `triangles`, küme köşeleri (`Vertex` 32 bayt) ve gerektiğinde ext (40 bayt), sınıf başına bir `DrawIndexedIndirectArgs` + sonda bir görünür düğüm sayacı, tek `indices` tamponu (STORAGE | INDEX, 12 bayt × üçgen). `indices` BÜTÜN görünümlerde yeniden kullanılır: her görünüm kendi compute geçişinin hemen ardından çizilir; boyu görünümler arası en büyük toplamdır. Küme köşeleri ve üçgenleri ana görünüm ile gölgede ortaktır ve yalnız geometri değişince büyür.
4. **Compute** (`cull_clusters`), öğe başına bir iş grubu, iki boyutlu dağıtım (`dispatch_size` gibi, 65535 sınırı): düğüm küresini sına → `args[sınıf].index_count`'u 3×üçgen kadar atomik artır → indeksleri yaz: `öğe << 8 | küme içi köşe`. Sınıfın dilim tabanı `args[sınıf].first_index`'tir, compute oradan okur. `instance_count` = 1. Ek `vis` tamponu YOK. Öğe sayısı 2^24'ü aşarsa küme yolunu kapat. **`dispatch_workgroups_indirect` YASAK** (çağrı başına ~0,4 ms doğrulama). Aşama başına en çok 8 depolama tamponu.
   İspatlar: `LeanAlgo/Cluster.lean` (`decode`, `fits`, `emit_le`), dilim ayrıklığı `LeanAlgo/Layout.lean`.
5. **Köşe shader'ı:** `vertex_index >> 8` → öğe → düğüm, köşe tabanı; öznitelikler depolamadan okunur ve **bugünkü `project` / `vertex_ext` / `project_shadow` işlevlerine aynen verilir**. Aritmetik iki yolda aynı olsun ki derinlikler bit bit tutsun. Shader kopyalama yok; ortak gövde + iki giriş. WGSL'de `vec3f` hizasına dikkat.
6. **Çizim:** küme çizimleri de aynı `RenderBundle`'a kaydedilir; sınıf başına bir `draw_indexed_indirect`. Dizin tamponu değişimi tekrarlanmasın diye önce örnekli gruplar, sonra kümeler.
7. **Önbellek:** gölgede kirli olmayan görünüm hiçbir küme işi yapmaz. Durağan sahnede yükleme 0, yeni kayıt yok. Yalnız dönüşüm değişince `items` yeniden yüklenmez.
8. `read_visible_count` iki yolun toplamıdır. `draw_calls` / `shadow_draws` gerçek çizim komutu sayısıdır (örnekli grup + küme sınıfı); buna dayanan eski sınamaları yalnız sayı değiştiği için güncelle ve hangisini neden değiştirdiğini yaz.
9. Küme yolu hiç kullanılmıyorsa ek tampon, compute ve boru hattı oluşturulmaz; 4 geometri × 50 bin örnekli sahne bugünkü kadar ucuz kalır.

## `cluster.rs` kullanım notları
- `packed >> 8`, `Items::classes` dizinidir; `ClassSlice::key` = `Layout::variants` değeri. `first_index` u32 cinsinden dilim tabanı.
- `select` girdisi: örnek sayıları `layout.bases` farklarından (sonuncusu için `layout.instances`), üçgen sayısı `draws.index_count / 3`. `items`'tan önce seçilen geometriler `ensure`'dan geçmeli. Geometri kimlikleri başka geometriyi gösterebilecekse (`SceneCache` `fresh`) `clear()`.
- `items` `None` dönerse o karede her şey bugünkü yoldan çizilir.
- Seçilen gruplar `Layout`'tan çıkarılırken geri kalanların `bases`, `instances`, `node_batch` numaraları yeniden sıkışık olmalı (gölgede görünüm dilimleri `instances`'a dayanır).

## Sınama (GPU yoksa `panic!`)
(a) Aynı sahne `Never` ve `Always` ile **bayt bayt aynı görüntü**: Basic/Standard, düz gölgelendirme, köşe rengi, beş harita, teğetli/teğetsiz, uv1 + uv dönüşümü, maske, çift yüz, saydam komşu, yönlü + nokta gölgesi, maskeli ve saydam gölge düşürenler. Tam çakışan yüzeylerden kaçın (sıra atomiktir). (b) 300 rastgele düğüm, 5 kamera: `read_visible_count` CPU ile aynı. (c) `Auto`: 2000 tek örnekli geometri → `draw_calls` sınıf sayısı kadar; 4 geometri × 1000 örnek → 4 çizim; karma sahnede toplam doğru ve görüntü `Never` ile aynı. (d) Düğüm ekleme/silme/gizleme, malzeme sınıfı değişmesi, sonradan geometri ekleme, iki sahne arasında geçiş, `Clustering` değiştirme: görüntü baştan kurulan çiziciyle aynı. (e) Durağan ikinci karede yükleme 0, kayıt yok, `shadow_views` 0. (f) 65535 öğeden çok küme (dağıtım satırı). (g) dejenere/boş geometri. (h) WGSL doğrulaması ve depolama tamponu sayısı ≤ 8.
Kum havuzunda gerçek GPU görünmezse SwiftShader kullan (`VK_ICD_FILENAMES`) ve yaz.

## Kabul ve teslim
Denetimler temiz, `todo!()` ve sahte uygulama yok, `cluster.rs`'teki geçici `allow(dead_code)` kalkmış. Rapor `crates/rustgen-render/RAPOR-KUME.md`: ne yaptın, neyi gerçekten koştun, neyi koşamadın, sapmalar. Kota ya da zaman biterse ağacı derlenir halde bırak ve kalanı yaz.
