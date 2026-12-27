# GPU’da morph hedefleri

## Sonuç

Çizici, morph kaymalarını köşe aşamasında artan hedef sırasıyla topluyor. Konum ve normal iskeletten önce değişiyor. Normal mevcut projeksiyon yolunda normalize ediliyor, teğet değişmiyor. Malzeme köşe rengini kullanıyorsa RGBA kayması da uygulanıyor. Opak, maskeli, saydam ve gölge çizimleri aynı morph hesabını kullanıyor.

## Değişen dosyalar

Tüm yollar `crates/rustgen-render/` altında.

| Dosyalar | İşlev |
| --- | --- |
| `src/morph.rs`, `src/buffers.rs`, `src/cache.rs` | Hedefleri paketleme, sürüm takibi, değişen aralıkların yüklenmesi ve tampon ömrü |
| `src/shaders.rs`, `src/shaders/morph.wgsl`, `src/shaders/reach.wgsl` | WGSL kaynaklarının birleştirilmesi, seyrek kayma hesabı ve yerel sınır artışı |
| `src/layout.rs`, `src/cluster.rs`, `src/clustered.rs` | Morph sınıf biti ve kümeli çizimden ayırma |
| `src/pipeline.rs`, `src/bundle.rs`, `src/lib.rs` | Pipeline seçimi, bağlama ve örnekli çizim |
| `src/skin.rs`, `src/transparent.rs` | Kemik küreleri, saydam eleme ve sıralı örneklerin güncellenmesi |
| `src/shadow.rs`, `src/shadow/cast.rs` | Gölge çizimi, eleme ve harita yenileme |
| `tests/morph.rs`, `tests/wgsl.rs` | Piksel, yükleme, yaşam döngüsü, WGSL ve kaynak sınırı testleri |
| `RAPOR-MORPH.md` | Bu rapor |

## Yerleşim ve maliyet

Görünür bir morph geometrisi varsa grup 3 iki salt okunur depolama tamponu bağlıyor. `MeshRef` 16 bayt kaldı. Hedef sayısı pipeline anahtarına girmiyor.

- `targets` her geometri için satır çiftlerini ve ardından kayan nokta bitleri olarak kaymaları saklıyor. Satır tabanından `2 × base_vertex × words` sarmalı olarak çıkarılıyor. Örnekler hedef verisini paylaşıyor.
- `state` ilk N sözcükte slot başına kayıt adresi tutuyor. Sıfır, kayıt olmadığını gösteriyor. Her kayıtta satır ve kayma tabanları, sözcük sayısı, adım, `reach`, etkinlik bitleri ve T ağırlık bulunuyor. `reach` için bir sözcük eklemek eleme ve kemik sınırı hesaplarının aynı kaydı kullanmasını sağlıyor. Dünya matrisi değiştiğinde bu kayıt yeniden yüklenmiyor.

Köşe başına her maske sözcüğü için bir satır ve yalnız etkin kesişimdeki her hedef için bir kayma okunuyor. Sıra, kesişimdeki bitlerin en düşüğünden başlayarak asıl satır maskesi üzerinden hesaplanıyor.

| Aşama | En çok depolama tamponu |
| --- | ---: |
| Morph ve iskeletli ana veya gölge köşe aşaması | 6 |
| Gölge alan fragment aşaması | 3 |
| Ana ve gölge eleme | 8 |
| Kemik sınırları | 7 |
| Kümeli eleme | 8 |

Tek sürüm ilerlemesinde yalnız değişen geçerli slotlar işleniyor. Arasında en çok 16 sözcük bulunan yazmalar birleşiyor. Sürüm atlanırsa bütün etkin kayıtlar güncelleniyor. Yapı değiştiğinde slot tablosu yeniden kuruluyor. Kullanımdan çıkan GPU tamponları açıkça yok ediliyor.

Saydam örneklerde sıralama için genişletilmemiş kürenin merkezi korunuyor. Yalnız ağırlık değiştiğinde CPU değişen örneklerin görünürlüğünü kontrol ediyor. Görünürlük değişirse sıralı kimlik tamponundaki ilgili giriş de yazılıyor. Tümü elenen gruplar çizilmiyor. Kısmen görünür gruplarda elenen girişler köşe aşamasında morph verisini okumadan dönüyor.

## Doğrulama

İlk beş morph testi uygulamadan önce başarısız oldu. İlk iki piksel karşılaştırmasında 309 ve 612 kanal farklıydı. Son çalıştırmada CPU’da `Morph::displace` ile hazırlanmış geometrilerle karşılaştırılan görüntülerde farklı kanal kalmadı.

Testler 1, 3, 32, 33 ve 70 hedefi, seyrek ve yoğun veriyi, negatif ve 1’i aşan ağırlıkları, kısa ve uzun ağırlık dizilerini, iskeleti, normal haritasını, maske ve saydamlığı, yön ve nokta gölgelerini kapsıyor. Aynı geometriyi kullanan 50 örnek tek çizim yaptı. Tek hedefli bir örneğin kaydı 28 bayt, bitişik 20 kaydın toplamı 560 bayttı. Yalnız ağırlık değiştiğinde ana paket yeniden kaydedilmedi. Yedi gölge görünümü yenilenirken sabit kamera verileri tekrar yüklenmedi. İzleyen sabit karede yükleme sıfırdı.

Ayrıca sahne ve geometri değişimi, slot sıkıştırma, iki çizicinin farklı sürümlerden güncellenmesi, `Clustering::Always`, morph kapalıyken WGSL metin eşitliği ve Naga ile aşama başına kaynak sınırları sınandı.

Komutlar depo kökünde aşağıdaki ortamla çalıştırıldı.

```sh
export CARGO_TARGET_DIR=target/astra
export VK_DRIVER_FILES=/usr/lib/chromium/vk_swiftshader_icd.json
nice -n 15 cargo test -p rustgen-render -j 6
nice -n 15 cargo clippy -p rustgen-render --all-targets -j 6 -- -D warnings
nice -n 15 cargo fmt -p rustgen-render --check
```

Üç komut da 0 koduyla tamamlandı. 102 test geçti, başarısız test yok. Mevcut `cluster::tests::build_time` ölçümü `#[ignore]` işaretli olduğu için atlandı. Clippy ve biçim denetimi temiz. İlk derlemede çekirdekte çıkan kullanılmayan `Vec3` uyarısı son çalıştırmalarda görünmedi. Çekirdeğe müdahale edilmedi.

## Bilinen sınırlar

Fiziksel GPU görünmedi. Vulkan testleri SwiftShader Device (Subzero), CPU üzerinde çalıştı. Tarayıcıda WASM, fiziksel GPU performansı ve ayırıcı düzeyinde bellek profili ölçülmedi. WGSL üreticisi mevcut köşe girişlerinin imzalarını ve gövdelerini kullanıyor. Bu girişlerin biçimi değişirse üreticiyle birlikte kontrol edilmeli.
