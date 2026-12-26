# Astra ortam haritası

## Uygulama

- Eşdikdörtgen doğrusal RGBA16F görüntüden GPU üzerinde dört örnekli kaynak küp ve tam mip zinciri üretiliyor. PMREM kenarı en az 256, son mip 8×8. İlk seviye doğrudan örnekleniyor. Ara seviyelerde 256 Hammersley örnekli GGX, son üç seviyede 16×16 kaynak yüzleri üzerinde tümlev kullanılıyor. Her mip ayrı bir sabit tampon kullanıyor. Mip üretiminde okuma ve yazma görünümleri ayrık.
- WebGPU CubeCamera yüzleri ve CubeTextureNode X terslemesi eşleniyor. HDRLoader için Y terslemesi örnekleme koordinatında uygulanıyor. Her iki eksen doğrusal süzgeç ve kenara kenetleme kullanıyor. Kaynakta boylam tekrarı yok. Birbirini tutmayan panorama uçlarını düzeltmiyoruz.
- Standard malzemelerinde son normal ve geometrik pürüz eklenmiş son roughness kullanılıyor. Yansıma yönü roughness⁴ ile normale yaklaşıyor. PMREM ışığı ortam ışığına ekleniyor ve ortak çoklu saçılma ile örtme hesabından geçiyor. Birim kuaterniyonun eşleniği, r188 dönüş matrisinin devriğini veriyor.
- Gölge ve ortam için iki bit dört boru hattı kümesini seçiyor. Kümeler gerektikçe kuruluyor. Ortam kapalıyken ortam bağları ve örneklemeleri yok. Kümeli, örnekli ve saydam çizimler aynı aydınlatmayı kullanıyor. Arka plan ayrı bir RenderBundle içinde 32×32 küreyle çiziliyor. Yeni bir düğüm taraması, isteğe bağlı GPU özelliği veya bağımlılık eklenmedi.

## Önbellek ve kaynakla farklar

- Sahne kimliği değişince önbellek boşalıyor. İki yuva aynı karede farklı ışık ve arka plan haritalarını veya sırayla kullanılan iki haritayı tutuyor. Üçüncüsü geldiğinde o karede gerekli olmayan en eski harita çıkarılıyor. Bellek sahneye eklenmiş harita sayısıyla büyümüyor. Harita başına tek bulanık sonuç tutuluyor.
- `FrameStats.environment_filtered` yalnızca o karede aydınlatma PMREM'i üretildiğinde doğru. Şiddet ve dönüş sabit tamponları değiştiriyor. Aynı ayarlarla sonraki karede ortam için yükleme ve kayıt yapılmıyor.
- r188 `BackgroundBlurNode`, bulanıklık değiştiğinde yeni bir küresel Gauss süzmesi istiyor. Bu, yalnız bulanıklık değişiminde hiç süzme yapılmaması beklentisiyle çelişiyor. Kaynağa uyarak sadece arka planı yeniliyoruz. Pozitif bulanıklıkta kaynak küp tutuluyor, değişen miktar için yeni Gauss sonucu hesaplanıyor ve bikübik örnekleniyor. Net ve bulanık yollar arasında ilk geçişte ek panorama yüklemesi gerekebilir.
- r188 net arka planda görüntü yüksekliğinde tek örnekli küp, bulanık arka planda 256–512 kenarlı dört örnekli kaynak, PMREM için genişliğin dörtte birinden türetilen ayrı çözünürlük kullanıyor. Aynı harita aynı hazırlıkta bir kez yükleniyor. Uyumlu kaynak küpler paylaşılıyor. Geçici dokular gönderimden sonra `destroy` ile bırakılıyor. Net arka plan daima seviye 0 okuduğu için kullanılmayan alt mipler üretilmiyor.
- r188 `Background.js` küreyi listenin başına ekliyor ve derinlik sınamasını kapatıyor. Teslim sözleşmesindeki çizim sırası uygulandı. Opaklardan sonra, saydamlardan önce, z = w, LessEqual ve derinlik yazmadan çiziliyor. Renk dönüşümü nesnelerle ortak.

## Doğrulama

Gerçek kart görünmedi. Vulkan sınamaları `VK_ICD_FILENAMES=/usr/lib/chromium/vk_swiftshader_icd.json` ile SwiftShader üzerinde çalıştı. Derleme dizini `CARGO_TARGET_DIR=target/lane-ortam` idi.

- `nice -n 15 cargo test -p rustgen-render --offline -j 6` geçti. 69 sınama başarılı, 0 başarısız. Önceden ölçüm olarak işaretlenmiş `cluster::tests::build_time` atlandı.
- `cargo check -p rustgen-render --lib --target wasm32-unknown-unknown --offline` geçti.
- `cargo clippy -p rustgen-render --all-targets --offline -- -D warnings` geçti. İlk denemede diğer şeritteki hdr.rs uyarıları engelledi. Bu dosyaya dokunulmadan tekrarlanan tam denetim temiz.
- `cargo fmt -p rustgen-render --check` geçti.

GPU sınamaları tek renkli metal küreleri, altı yüzü, eğik ışınları, üç eksende 90° dönüşü, normal ve örtme haritalarını, pürüzü, ortam ışığı toplamını, Basic ve saydamları, arka plan sırasını, dikişi, kamera ötelemesini ve önbellek geçişlerini kapsıyor. Dört gölge ve ortam birleşiminde yeni çiziciyle ve Never/Always arasında bayt eşitliği sınandı. Naga giriş noktası başına 16 doku, 16 örnekleyici ve 8 depolama tamponu sınırlarını denetliyor.

1×1, 2×1 ve farklı en boy oranlarının yanında 4096×2048 HDR sınamasında 11 kaynak ve 8 PMREM seviyesi doğrulandı. Tüm PMREM seviyelerinde iki yarımküre deseninin ortalaması kaynak ortalamasından 0,005'ten az saptı. Kontrast azaldı ve 1000 kat parlak güneş sonlu kaldı.

Atlas'ın gerçek kartta three.js r188 WebGPU ile piksel karşılaştırması yapılmadı. Ortalama farkın 0,1/255 altında olduğu henüz doğrulanmadı.

## Atlas'ın sonradan değiştirdikleri
Bağımsız inceleme (Opus 5.6) üç bulgu verdi; hepsi testle doğrulanıp düzeltildi:
- Bırakılan küpler `destroy` ediliyor; tarayıcıda çöp toplayıcıyı beklemiyor.
- Doku sınırını aşan harita çökmek yerine blok ortalamasıyla küçültülüyor (`EnvironmentMap::shrink`).
- Arka plan boru hattı hedef biçimi başına saklanıyor; açıp kapamak yeniden derlemiyor.
Gerçek kartta three.js r188 WebGPU ile on sahnede piksel karşılaştırması yapıldı: ortalama fark ≤ 0,055/255.
