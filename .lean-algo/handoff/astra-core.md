# Handoff — Astra / rustgen-core
Bu dosya tek kaynaktır. Baştan sona oku. Burada yazmayan bir algoritma ya da veri yapısı seçme; sapma gerekiyorsa uygulama, raporda yaz.

## Görev
`crates/rustgen-core/src/*.rs` iskeletindeki bütün `todo!()`ları doldur. **Genel imzaları, alan adlarını ve `repr(C)` düzenlerini değiştirme**: yanındaki şerit aynı anda bunlara karşı yazıyor. İmzalar her an derlenir kalsın. Özel alan ve özel fonksiyon ekleyebilirsin.
- OWNS: `crates/rustgen-core/**`
- DOKUNMA: `crates/rustgen-render/**` (başka şerit), `crates/rustgen-web/**`, kök `Cargo.toml`, `bench/**`, `docs/**`, `.lean-algo/**`. git komutu çalıştırma. Yeni bağımlılık yok. Ağ yok.
- Komutlar: `CARGO_TARGET_DIR=target/lane-core nice -n 15 cargo test -p rustgen-core --offline -j 6`

## A1 — dünya matrisi yayılımı (`Scene::update`)
- Problem: n ∈ [0, 1e6] düğümlük orman, bir kısmı kirli. Kirli olanların ve bütün altlarının dünya matrisi yenilenir.
- Algoritma: yoğun diziler (slot). Değişmez: `parent_slot < slot`. Tek ileri geçiş: `etkilenen[i] = kirli[i] || (ebeveyn var && etkilenen[ebeveyn])`; etkilenense `world[i] = world[ebeveyn] ∘ TRS(i)`. Geçiş sonunda bayraklar temizlenir. Hiç kirli yoksa erken dön (O(1) sayaçla).
- Sayılan işlem: etkilenen düğüm başına bir bileşim. Lean: `World.pass_cost` = etkilenen düğüm sayısı (tam), `pass_correct`.
- Tahmin (düğüm i, i<1024 kök, değilse ebeveyn (i-1)/2; i%10==0 kirli): {"1000":100,"10000":3331,"100000":56034,"1000000":712682}
- Yasak: özyineleme, düğüm başına heap ayırma, kare başına Vec ayırma (tamponları yeniden kullan), HashMap, ebeveyni olmayan düğümde gereksiz matris çarpımı, trait nesnesi.
- `World` satır öncelikli 3x4'tür ve doğrudan yazılır. Düz (ebeveynsiz) kirli düğüm yolu özellikle hızlı olmalı: 100 bin düğüm, tek iş parçacığında, 2 ms'nin altı hedef. wasm32+simd128'de de iyi vektörleşsin.
- `dirty_ranges`: aynı geçişte üret; aradaki boşluk < 64 slot ise birleştir.

## A2 — yapı değişikliği
- Ekleme sona yapılır (değişmez kendiliğinden korunur), amortize O(1). `NodeId` → slot eşlemesi + kuşak sayacı.
- `remove`: tek ileri geçişte altları işaretle, dizileri sırayı koruyarak sıkıştır. O(n). Çok düğüm silen kullanıcı için kabul.
- `set_parent`: döngü kontrolü (ebeveyn zinciri). Yeni ebeveynin slotu küçükse yalnız bağı değiştir; değilse sırayı derinliğe göre kararlı sayma sıralamasıyla yeniden kur, O(n). Taşınan düğüm kirli olur. Yerel dönüşüm korunur (three.js `add` gibi).
- Yeni slot sırası oluşunca bütün diziler ve eşleme tutarlı kalmalı.
- Görünürlük: `mesh_refs[i].visible` = kendisi ve bütün ataları görünür. Değişince tek geçişte yenile. `structure_version` artar.

## Geometri, kamera, malzeme
- Referans kaynak: `bench/web/node_modules/three/src/{geometries,cameras,math}`. Üreteçlerde köşe sayısı, sırası, indeksler, normal ve uv three.js ile aynı. `sphere`: üreteçler için three.js `computeBoundingSphere` eşdeğeri (kutu merkezi + en uzak köşe).
- `projection`: sağ el, derinlik 0..1. `view`: `lookAt(target)`.
- `hex`: three.js'in sRGB→doğrusal dönüşümü.

## Ölçüm sözleşmesi (`benches/world.rs`, harness=false)
`cargo bench -p rustgen-core --features ops-counter` → yukarıdaki orman için n = 1000, 10000, 100000, 1000000; her n için en az 7 tekrar + 1 ısınma, ortanca; satır başına `{"n":..,"ops":..,"ns":..}`. `ops` = `UpdateStats.recomputed`. Girdi üretimi süreye girmez.
Ardından stderr'e: düz 100000 düğüm, hepsi kirli, ortanca ms. Toplam koşu 20 saniyeyi geçmesin.

## Kabul
- Bütün testler geçer; clippy uyarısız. `todo!()` kalmaz, sahte ya da kısmi uygulama yok.
- Rastgele işlem testi (sabit tohum, en az 5000 işlem: ekle, sil, taşı, gizle, dönüştür, güncelle): her güncellemede bütün dünya matrisleri, basit özyinelemeli referansla 1e-3 göreli hata içinde; değişmezler, görünürlük, `dirty_ranges`'in değişen her slotu kapsaması ve bayat tutamacın reddi kontrol edilir.
- Geometri testleri: köşe/indeks sayıları three.js formülleriyle; normaller birim; sarım dışa bakar.
## Teslim
Kısa rapor: ne yaptın, hangi testler geçti (gerçek çıktı), ölçülen sayılar, sapmalar. Olmayan bir şeyi oldu diye yazma.
