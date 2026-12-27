# Devir: morph hedefleri (çizici), rustgen v0.9
Çiziciye GPU'da morph ekle. Çekirdek verisi hazır ve testli: `crates/rustgen-core/src/morph.rs`. glTF'i, wasm köprüsünü ve JS'i aynı anda Atlas yazıyor.

## Sahip olduğun dosyalar
`crates/rustgen-render/**`. **Dokunma:** diğer her şey (`rustgen-core`, `rustgen-gltf`, `rustgen-web`, `js/`, `bench/`, `docs/`, `README.md`, git). Çekirdekte bir eksik görürsen raporla, değiştirme.

## Çekirdekten gelen
- `Geometry::morph: Option<Morph>`: `targets()` T, `words()` = ⌈T/32⌉, `stride()` 3|6|10 (konum | +normal | +renk rgba), `rows()` `[köşe*words + sözcük] = [hedef haritası, ilk kaymanın sırası]`, `deltas()` (`sıra*stride`), `reach(weights)`. Kaymalar hep görelidir. Renk oynuyorsa `ext` doludur. `Geometry::sphere` morph'suz köşelerindir.
- `Scene::morph_weights(id)`: T'den kısa (eksik 0) ya da uzun (fazlası yok sayılır) olabilir; boş = hepsi 0. `Scene::morph_version()`, `Scene::changed_morphs()` (`dirty_ranges` gibi: yalnız son artışınki; silinmiş tutamaç içerebilir; bir adımdan fazla geride kalan çizici hepsini yazar).
- `Morph::displace(köşe, ağırlıklar)`: GPU hesabının CPU'daki hakemi.

## Algoritma (kanıtı `.lean-algo/lean/LeanAlgo/Morph.lean`, kararlar `.lean-algo/results/morph.md`)
Köşe shader'ında, artan hedef sırasıyla (three.js ile aynı toplama sırası, bit eşliği için):
```
for word in 0..words:
  row = rows[köşe*words + word]; both = row.mask & active[word]
  while both != 0: bit = firstTrailingBit(both); both &= both-1
    at = (row.first + countOneBits(row.mask & ((1<<bit)-1))) * stride
    w = weights[word*32+bit]; p += deltas[at..]*w; stride>=6: n += ...; stride==10: color += ...
```
`active` haritası (ağırlık ≠ 0) CPU'da, yalnız değişen mesh için kurulur. Köşe başına okuma tam `words + |etkin ∩ köşeyi oynatan|` olmalı.
- Sıra: morph → iskelet → dünya matrisi. Normal kaydırıldıktan sonra ara normalize yok; mevcut yol sonunda zaten normalize ediyor. Teğet kaymaz (three.js gibi). Renk: `vertex_colors` açıkken köşe rengine eklenir (three.js r188 `src/nodes/accessors/Morph.js`).
- `@builtin(vertex_index)` WebGPU'da `base_vertex`'i içerir; satır tabanını buna göre kaydır (u32 sarmalı çıkarma).

## Yerleşim (öneri; daha iyisi varsa gerekçesiyle değiştir)
Köşe aşamasına en çok iki ek depolama tamponu: (a) değişmeyen `rows` + `deltas` (tek `array<u32>`, bitcast), yalnız geometri değişince; (b) `state`: ilk N sözcük slot → kayıt yeri, kayıt = {satır tabanı, delta tabanı, words, stride, active[words], weights[T]}. Aşama başına 8 depolama tamponu sınırı aşılmaz (iskelet + gölge + saydam birlikte de). Aynı hedefleri olan 500 kopya tek örnekli çizimdir; `MeshRef` 16 bayt kalır.
Morph'suz sahne ne bellek, ne bağlama, ne yeni shader, ne pipeline bedeli öder; ürettiği WGSL değişmez. Sınıf anahtarına iskeletteki gibi bir `morph` biti girer (geometrinin `morph`'u var ve mesh görünür). Kümeli yol morph'luları almaz (`Clustering::Always` dahil).

## Davranış
- **Yollar:** opak, maskeli, saydam, gölge (yön + nokta), iskeletli ve iskeletsiz, ext'li ve ext'siz; bütün birleşimler. Shader metnini birleşim sayısı kadar elle çoğaltma.
- **Görünürlük:** iskeletsizde yerel küre yarıçapı + `reach`; iskeletlide her kemik küresinin bağlama uzayı yarıçapı + `reach` (kemik matrisi öncesi). `displaced_within` bunu kapsar. Saydam yolun CPU elemesi de aynı. Dünya matrisi değişince CPU'da yeniden hesap gerekmesin (küre yerel kalsın). Saydam sıralama anahtarı değişmez.
- **Yalnız ağırlık değişen kare:** değişen mesh'lerin kaydı (+ gerekiyorsa küresi) yüklenir; `bundle_recorded == false`, yeniden bağlama yok, CPU'da O(düğüm) iş yok, karede ayırma yok (tekrar kullanılan ara vektör olabilir). Çok sayıda değişen kayıt tek tek `write_buffer` yerine birleştirilmiş aralıklarla yazılır (`dirty_ranges`'teki gibi yakın aralıklar birleşir). Gölge haritaları yenilenir, iskeletli sınırlar yeniden hesaplanır. Ağırlık değişmiyorsa hiçbiri olmaz.
- `set_mesh`, `set_geometry` (hedef sayısı değişir, morph kalkar), düğüm silme, slot sıkıştırma, aynı sahneyi iki çizici, başka sahneye geçiş doğru çalışır. Bırakılan tampon tarayıcıda birikmesin (`skin.rs`'teki `lists` gibi).

## Yasak kalıplar
Mesh başına tampon/bağlama grubu/çizim, bütün hedefleri gezmek, her karede bütün ağırlıkları yüklemek, T'yi shader sabiti yapıp pipeline çoğaltmak, önce test yazmadan "çalışıyor" demek.

## Testler (`tests/morph.rs`; önce başarısız olduğunu gör)
Hakem: aynı geometrinin CPU'da `displace` ile kaydırılmış kopyası, piksel eş. (1) T = 1, 3, 32, 33, 70; seyrek + yoğun, negatif ve 1'den büyük ağırlık, Standard ışıklı (normal da oynar); (2) yalnız konum / yalnız normal / renkli hedef; (3) iskeletle birlikte; (4) yön ve nokta ışığı gölgesi, maskeli, saydam, normal haritalı; (5) 50 kopya farklı ağırlıkta tek çizim; (6) temel küresinin dışına ağırlıkla çıkan mesh ekrandan ve gölgeden silinmez, dışarıdaki sayılmaz; (7) ağırlık karesinde `bundle_recorded == false`, `uploaded_bytes` değişen mesh sayısıyla orantılı, değişmeyen karede 0; (8) yaşam döngüsü maddeleri; (9) `Clustering::Always` ile karışık sahne; (10) morph'suz sahnenin WGSL'i eskisiyle aynı.

## Kabul
`cargo test -p rustgen-render`, `cargo clippy -p rustgen-render --all-targets -- -D warnings`, `cargo fmt -p rustgen-render --check` temiz. `CARGO_TARGET_DIR=target/astra nice -n 15 cargo ... -j 6` kullan. GPU görünmüyorsa SwiftShader/lavapipe'ta koş, hangisi olduğunu yaz.
Kod kısa ve düz; yorum yalnız neden gerektiğinde. Rapor: değişen dosyalar, komut sonuçları, son yerleşim, depolama tamponu sayısı, bilinen eksikler.
