# Astra gölge haritaları

Yönlü ışık başına bir, nokta ışığı başına altı `Depth24Plus` görünümü ekledim. `Layout::group` görünür CAST düğümlerini geometri, yüz seçimi ve gerekiyorsa renk dokusu kümesi ile UV kanalına göre grupluyor. `draw_calls` ve `read_visible_count` yalnız ana kamerayı kapsıyor.

Her kirli görünüm için GPU bir dispatch ile düğümleri tarıyor, grubu olmayanları küre sınamasından önce eliyor. Boş sahnede yalnız harita temizleniyor. Görünür dizin `v*M + base[g] + j`, dolaylı çizim dizini `v*G + g`. Depolama bağları sıfırdan başlıyor, kamera dilimleri aygıtın uniform hizasına uyuyor. Her görünüm kendi `RenderBundle` kaydını kullanıyor. `first_instance` sıfır.

Önbellek sahneyi, yapı ve dünya sürümlerini, gölge düşüren malzemeleri ve katman başına kamera matrisleriyle boyutu izliyor. Ana kameranın mevcut saydam sıralaması CPU’da kalıyor. Durağan karelerde sıralı tampon tekrar kullanılıyor.

Standard malzemelerde beş Vogel örnekli PCF yalnız ilgili ışığın doğrudan katkısını etkiliyor. RECEIVE biti malzeme dizininin üst bitinde. Gölgesiz shader yolunda ek bağ veya dünya konumu yok.

## Kaynak ve sapmalar

İncelenen three.js r188 koduyla sözleşme arasında sonucu değiştiren bir çelişki bulmadım. Derinlik karşılaştırması `LessEqual`. `NodeMaterial.js` pozitif eşikte eşit alfayı da atıyor. Dokusuz maskede alfa 1 olduğundan eşik en az 1 ise düğüm gruba girmiyor. Blend tüm yüzeyiyle gölge düşürüyor.

Sözleşme gereği r188’in otomatik güncellemesi yerine görünüm önbelleği, ayrı haritalar yerine doku dizileri kullanılıyor. Yönlü ışıklar kendi karelerine çiziliyor. Nokta ışıklarının tümü, küçük boyut isteyenler dahil, çizim ve PCF için en büyük gerçek küp kenarını kullanıyor. Kenarlar 1 ile aygıt sınırı arasında tutuluyor.

## Denetimler

Fiziksel GPU görünmedi. `VK_ICD_FILENAMES` ile yerel SwiftShader Vulkan sürücüsünü seçtim. Hedef dizin `target/lane-golge` idi.

- `nice -n 15 cargo test -p rustgen-render --offline -j 6` ile 44 test geçti. 3 birim, 23 önceki GPU, 13 yeni gölge ve 5 WGSL testi çalıştı.
- Yönlü gölge CPU hesabıyla, altı küp yüzü asimetrik engellerle doğrulandı. Önbellek testlerinde görüntüler yeni çiziciyle bayt bayt uyuştu. 4 geometri × 8 malzeme 4 gölge grubuna indi. 2000 geometride ikinci karede `shadow_views=0`, `uploaded_bytes=0`, `bundle_recorded=false` ölçüldü.
- `cargo check -p rustgen-render --lib --target wasm32-unknown-unknown --offline` ve `cargo fmt -p rustgen-render --check` geçti.
- `cargo clippy -p rustgen-render --all-targets --offline` başarılı oldu. Tek uyarı kapsam dışı `rustgen-core/src/scene.rs:427` satırında `clippy::precedence`. Çekirdeği değiştirmedim. Aynı komut `--no-deps -- -D warnings` ile uyarısız geçti.

Atlas’a ayrılan fiziksel kart testlerini, three.js r188 WebGPU piksel karşılaştırmasını ve hız ölçümünü çalıştırmadım. Ortalama fark hedefi henüz doğrulanmadı.
