# Astra V3s kümeli çizim

## Sonuç

SwiftShader üzerinde 59 test geçti. Test edilen sahnelerde `Never` ve `Always` aynı görüntü baytlarını üretti. `Auto` ile tek sınıftaki 2.000 geometri bir çizime indi. Dört geometriye dağılmış 4.000 örnek dört çizimde kaldı. Bunlar komut sayılarıdır. Fiziksel GPU veya tarayıcı süreleri ölçülmedi.

## Uygulama

- `Clustering` varsayılan olarak `Auto`. `Renderer::set_clustering` kip değiştiğinde bir sonraki karede ana görünümü ve gölge gruplarını yeniden kuruyor. Saydam ana çizimler sıralı yolda kalıyor. Saydam gölge düşürenler gölge sınıflarına katılıyor.
- `src/cluster.rs` içindeki seçim, bölme ve öğe sıralama kodunu kullandım. Bu dosyada yalnızca geçici `allow(dead_code)` satırını kaldırdım. `src/clustered.rs` seçilen düğümleri örnekli yoldan çıkarıyor, kalan grup numaralarını ve tabanları sıkıştırıyor. Sahne kimliği yenilendiğinde geometri önbelleğini temizliyor.
- Ana görünüm ve gölgeler küme köşelerini, ek öznitelikleri, üçgenleri ve tek indeks tamponunu paylaşıyor. Öğeler ve dolaylı çizim argümanları ana görünüm ve gölge için ayrı. Gölge kameraları kendi hesaplamalarının hemen ardından çiziliyor. Temiz kameralar atlanıyor. Seçim yoksa küme GPU kaynakları ve boru hatları oluşturulmuyor.
- `cull_clusters` öğe başına 128 iş parçacığı çalıştırıyor. İlk iş parçacığı küreyi sınayıp sınıfın diliminden yer ayırıyor. Bir düğümün ardışık öğelerinden yalnızca ilki görünürlük sayacını artırıyor. Dağıtım iki boyutlu ve doğrudan. Küme hesaplaması yedi depolama tamponu kullanıyor.
- İki köşe yolu aynı izdüşüm ve öznitelik hesaplarını çağırıyor. Sıkı paketlenmiş depolama alanları için WGSL'de 32 ve 40 baytlık adımlar korunuyor. Aynı çizim paketinde önce örnekli gruplar, sonra her küme sınıfı için bir dolaylı çizim kaydediliyor.

## Sınamalar

- `tests/gpu.rs` içinde 300 rastgele düğümü beş kameradan CPU ile karşılaştırdım. 65.537 öğede yalnız son öğenin göründüğü kareyi ve dönüşüm sonrası sıfırlanan sayacı sınadım. Tek dönüşüm 48 bayt yükledi ve kayıt değişmedi. Karma çizim, boş ve dejenere geometriler de kapsandı.
- `tests/shadows.rs` içinde Basic ve Standard, düz gölgelendirme, köşe rengi, beş harita, teğetli ve teğetsiz köşeler, UV0 ve dönüşümlü UV1, maske, çift yüz ve saydam komşu birlikte sınandı. Yönlü ışık ve nokta ışığı yedi görünüm üretti. Durağan ikinci karede yükleme ve yenilenen gölge görünümü sıfırdı, paket kaydedilmedi.
- Ekleme, gizleme, gösterme, silme, sınıf değiştirme, sonradan geometri ekleme, sahne ve kip değiştirme sonrasında görüntü yeni bir çiziciyle karşılaştırıldı. Karma gölge sahnesinde 201 gölge komutu ikiye indi. Yalnız yönlü ışığın haritası yenilendiğinde de görüntü `Never` ile eşleşti.
- `tests/wgsl.rs` her giriş noktası için Naga doğrulamasına ek olarak kullanılan depolama tamponlarının sayısını sekizle sınırlıyor.

### Eski sınamalarda değişen beklentiler

| Sınama | Eski | Yeni | Gerekçe |
| --- | ---: | ---: | --- |
| `two_thousand_geometries_bundle_and_frustum` | 2.000 | 1 | İki renk aynı Basic sınıfında |
| `five_thousand_static_draws_reuse_one_recording` | 5.000 | 1 | Tüm düzlemler aynı sınıfta |
| `groups_only_depend_on_shadow_state_and_static_frames_upload_nothing` | 2.000 | 1 | Tüm düşürenler aynı gölge sınıfında, önbellekteki görünüm de aynı sayıyı bildiriyor |

## Çalıştırılan denetimler

Fiziksel GPU görünmedi. Vulkan testleri SwiftShader Device (Subzero) üzerinde çalıştı. Aşağıdaki dört komut da başarıyla tamamlandı.

```sh
export CARGO_TARGET_DIR=target/lane-kume
export VK_ICD_FILENAMES=/usr/lib/chromium/vk_swiftshader_icd.json
nice -n 15 cargo test -p rustgen-render --offline -j 6
cargo check -p rustgen-render --lib --target wasm32-unknown-unknown --offline
cargo clippy -p rustgen-render --all-targets --offline -- -D warnings
cargo fmt -p rustgen-render --check
```

11 birim, 27 GPU, 16 gölge ve 5 WGSL testi geçti. Mevcut `#[ignore]` işaretli `cluster::tests::build_time` ölçümü çalışmadı. WASM için derleme denetimi yapıldı. Tarayıcıda çalıştırma ve fiziksel GPU doğrulaması yapılmadı.

## Uygulama tercihleri ve sınırlar

- Öğe veya indeks taşmasına ek olarak cihazın depolama bağlama ya da tampon boyutu sınırı aşılırsa iki yol da o gruplama için örnekli çizime dönüyor. Öğe taşması mevcut CPU testiyle sınandı. Cihaz sınırı gerçek bir GPU'da zorlanmadı.
- Paylaşılan indeks tamponu en büyük görünümün gereksinimine göre mevcut `grow` yordamıyla büyüyor. Kapasite daha küçük karelerde korunuyor. Geometri tamponu değiştiğinde içeriği yeniden yükleniyor, yeterli kapasitede yalnız eklenen aralık yazılıyor.
- Sınıf içinde atomik yer ayırma sırası değişebilir. Görüntü karşılaştırmalarında eş derinlikte tam çakışan yüzeyler kullanılmadı.

## Atlas'ın sonradan değiştirdikleri
Bağımsız inceleme (Opus 5.6) iki hata buldu, ikisi de önce başarısız olan testle doğrulandı ve düzeltildi:
- Atomik yer ayırma eş derinlikte titremeye yol açıyordu. Kümelere sabit indeks yeri verildi; dolaylı argüman tamponu kalktı, çizim doğrudan.
- Aynı adrese konan yeni sahne eski küme verisini kullanıyordu. `Scene::id` eklendi, adres karşılaştırması kalktı.
Ayrıca eski `Batch` tamponları bırakılırken `destroy` ediliyor (tarayıcıda bellek birikmesin).
