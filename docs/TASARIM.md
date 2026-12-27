# rustgen — tasarım

three.js'in sahne modelini (Scene, Mesh, Material, Camera) Rust'ta, GPU'nun yönettiği bir çiziciyle sunar.
Tarayıcıda WebGPU (wasm), masaüstünde Vulkan/Metal/DX12.

## Neden hızlı olmalı
three.js her karede her nesne için ayrı iş yapar: matris bileşimi, görünürlük testi, sıralama, uniform yükleme, çizim çağrısı.
Maliyet nesne sayısıyla büyür. rustgen'de:
1. Sahne düz dizilerdedir, ebeveyn çocuktan önce gelir. Yalnız kirli düğüm ve altı yeniden hesaplanır (`Lean: World.pass_cost`).
2. Dünya matrisleri GPU'da kalıcıdır; yalnız değişen aralıklar yüklenir.
3. Görünürlük testi compute shader'dadır; her grubun örnek sayısını GPU yazar.
4. Malzeme değerleri tek tampondadır, bu yüzden farklı renk ayrı çizim gerektirmez. Çizim sayısı = (gölgelendirme, yüz, geometri) çeşidi.
5. Kullanıcı elle InstancedMesh yazmaz; ayrı mesh'ler kendiliğinden birleşir.

## Doku (v0.2)
Aynı boyuttaki dokular bir `texture_2d_array` sayfasında toplanır; katman numarası malzeme tamponundadır. Farklı dokulu malzemeler böylece aynı grupta çizilir. Tarayıcıda bindless gerekmez.
Opak çizimler `RenderBundle`'a bir kez kaydedilir; kare başına CPU maliyeti geometri çeşidinden bağımsızdır. Saydamlar CPU'da arkadan öne sıralanır.

## Kümeli çizim (v0.4)
Tarayıcıda darboğaz çizim komutu sayısıdır: komut başına ~0,17 µs, 2000 geometri × 7 görünüm = 14.000 komut (`bench/deney/RAPOR.md`).
- Örnek × üçgen ≤ 1000 olan gruplar, en az 200 taneyse, kümelere (≤128 üçgen, ≤256 köşe) bölünür. Diğerleri örnekli yolda kalır.
- Compute her görünümde kümeleri sınar ve ortak indeks tamponuna yazar: `öğe << 8 | köşe`. Sınıf (varyant + doku kümesi) başına tek çizim; köşe shader'ı düğümü ve köşeyi depolamadan okur.
- Her kümenin indeks yeri **sabittir**, elenen küme boş üçgen yazar. Atomik yer ayırma daha az üçgen çizdiriyordu ama eş derinlikte piksellerin kareden kareye değişmesine yol açıyordu.
- `Renderer::set_clustering(Never | Always)` deneme ve hata ayıklama içindir.

## Ortam haritası (v0.5)
- three.js r188'in PMREM yöntemi: eşdikdörtgen → küp → pürüze göre süzülmüş mipler. GPU'da, harita ilk kullanıldığında bir kez.
- Gölge ve ortam iki bağımsız bit; dört gölgelendirici çeşidinden yalnız kullanılan derlenir. Ortam yokken bağlama da okuma da yok.
- Arka plan opaklardan sonra uzak düzlemde çizilir, kapanan pikselde iş olmaz. three.js'in küresiyle aynı yön hesabı.
- Süzülmüş iki harita saklanır; üçüncüsü en eskiyi çıkarır.

## Ton eşleme (v0.6)
- three.js r188'in altı eğrisi (`frame.wgsl`). three.js WebGPU sahneyi hep ara dokuya çizip ekran geçişinde dönüştürür. rustgen opak karede eğriyi parça gölgelendiricisinde uygular, ara doku ve geçiş yok.
- Saydam yüzey varsa karışım doğrusal ışıkta yapılmalıdır; o karede zaten var olan ekran geçişi eğriyi uygular.
- Eğri ve pozlama uniform'dadır, çeşit üretmez: değişince derleme de kayıt da yok.
- Arka plan rengi temizleme değeridir, gölgelendiriciden geçmez; aynı eğriyi CPU'da `ToneMapping::apply` uygular. İki kopyanın eşliği `tests/tone.rs`'te, three.js'le eşliği `tone.rs`'teki piksel tablosunda sınanır.
- Işık f16'nın en büyük değerine kenetlenir; sonsuz, eğrilerde NaN (siyah nokta) üretirdi.

## JavaScript API'si (v0.7)
- Sahne ağacı saf JS'tir (`js/src/node.js`), wasm'daki sahne onun kopyasıdır. Tek geçit `js/src/bridge.js`: yazmalar kirli listelerine girer, `render` onları ortak ara bellekle topluca aktarır. Nesne başına wasm çağrısı yok; değişmeyen nesne gezilmez.
- Dönüşümler nesne alanlarında değil, 256 düğümlük `Float64Array` parçalarında durur. V8'de her ondalık alan ayrı bir kutudur; parçalar hem kurulumu hem yazmayı ~1,7 kat hızlandırdı. Parça, içindeki son düğüm toplanınca kendiliğinden toplanır, elle bırakma gerekmez.
- `rotation` ve `quaternion`'dan son yazılan esastır, öteki okunana kadar hesaplanmaz. Euler → dördey dönüşümü Rust'ta, dörtlü SIMD ile.
- Ağaç değişikliği son duruma göre uzlaştırılır: ekle → ebeveyn değiştir → sil. Aynı karede silinip geri eklenen nesne hiçbir şey aktarmaz. Çekirdekte üçü de tek geçiştir (`LeanAlgo/Batch.lean`, `.lean-algo/results/toplu.md`).
- Kaynaklar (geometri, malzeme, doku) sahne başına sayaçlıdır; `dispose` son kullanan gidince numarayı geri verir. Kaynak sahneyi zayıf tutar; ortak bir malzeme bırakılmış sahneyi bellekte yaşatmaz.
- Bozuk kaynak (yanlış uzunlukta dizi, biçimsiz doku) aktarımı yarıda kesmez: yeri boş kalır, hata kare sonunda atılır.
- Çizimle ilgisi olmayan three.js sınıfları değiştirilmeden kopyalanır (`js/vendor.mjs`): davranış tanım gereği aynıdır ve three.js eklentileri çalışır.

## Animasyon ve iskelet (v0.8)
- **Örnekleme** (`rustgen-core/src/animation.rs`): zaman dizisi ortak kanallar bir kümedir; tek arama yapılır, değerler anahtar başına bitişik satırdadır. İmleç ileri yürür, bütün oynatma en çok anahtar sayısı kadar adım atar (`LeanAlgo/Anim.lean: play_linear`). Karıştırma sırası ve formülleri three.js `PropertyMixer`'ınkidir.
- **Zamanlama** three.js'in kendi `AnimationMixer`/`AnimationAction` kodudur; yalnız iz hesabı Rust'a iner. Rust'ın karşılamadığı izler (malzeme, görünürlük, düzgün eğri) JS yolunda kalır.
- **Kemik değerleri JS'e kopyalanmaz.** Karıştırıcının hesap numarası artar; bir kemiğin `position`'ı ya da `matrixWorld`'ü okunursa yalnız o düğüm çekilir. Duran animasyon elle yazılanı ezmez, three.js gibi.
- **Palet GPU'dadır:** dünya matrisleri zaten orada olduğu için `dünya × ters bağlama` compute'ta çarpılır. Köşe shader'ı dört kemiği harmanlayıp düğümün dünya matrisi yerine koyar. Aynı geometrinin bütün kopyaları tek örnekli çizimdir.
- **Görünürlük küresi** her karede duruştan hesaplanır: kemik başına bağlama küresi taşınır, kutuları birleştirilir (`blend_in_range`: ağırlıklı ortalama aralıktan çıkamaz). three.js küreyi bir kez, ilk duruşta hesaplar.

## Morph hedefleri (v0.9)
- **Sıkışık saklama** (`rustgen-core/src/morph.rs`): köşe başına bir bit haritası hangi hedeflerin onu oynattığını söyler, yalnız sıfırdan farklı kaymalar saklanır. Kaymanın yeri, haritada kendinden önceki bitlerin sayısıdır.
- **Köşe shader'ı** bu haritayı mesh'in "ağırlığı sıfır değil" haritasıyla kesiştirir ve yalnız kesişimdeki kaymaları okur: köşe başına `5 + 3⌈T/32⌉ + (1+s)·|etkin ∩ köşeyi oynatan|` sözcük (s: 3 konum, 6 normalle, 10 renkle). three.js her köşede bütün ağırlıkları ve etkin her hedefi okur. İspat `LeanAlgo/Morph.lean`: sonuç aynı, 8 hedeften başlayarak hiçbir girdide daha çok okuma yok (altında en çok 7 sözcük fazla), okunan her kayma gerekli.
- **Compute ile önceden hesaplamak** reddedildi: kopya başına ayrı köşe tamponu ister, örnekli çizimi böler ve ekranda olmayan kopyayı da hesaplar.
- Mutlak hedefler yüklenirken kaymaya çevrilir; toplama sırası three.js'inkidir.
- **Görünürlük:** küre `Σ|ağırlık| · hedefin en büyük kayması` kadar büyür (`displaced_within`). three.js küreyi ağırlıklardan bağımsız kurar; 1'i aşan ağırlıkta mesh erken silinebilir.
- **Ağırlıklar** animasyonda dörderli bağlar olarak örneklenir (`Channel::Weights`), sonra mesh'in düz JS dizisine yazılır. Kemiklerdeki gibi wasm'da bırakılmaz: dizi başvurusu tutan kod (arayüz kaydırıcısı gibi) bayat değer görmesin. Değişen mesh'in ağırlıkları GPU'ya gider, `RenderBundle` yeniden kaydedilmez.

## npm paketi ve tipler (v0.10)
- Paket derlenmemiş ES modülleridir; tek ikili dosya wasm'dır ve `new URL(..., import.meta.url)` ile bulunur. Vite 8 ve webpack 5 bunu kendiliğinden taşır, taşımayanda hata ne yapılacağını söyler.
- Kopyalanan three.js dosyalarının tipleri `@types/three`'nin aynı yoldaki dosyalarıdır (`vendor.mjs`), `@types/three` bağımlılık değildir: onun `Object3D`'si bizimkinde olmayan üyeler ister. Kendi sınıflarımızın tipleri `src/*.d.ts`'te elle yazılıdır.
- `test/tipler.test.js` tipleri çalışan API'yle karşılaştırır: üyeler `keyof` ile iki yönde, varsayılan değerler tek tek. Yeni bir üye tipe yazılmadan test geçmez.
- Etkisi olmayan özellikler tipte `@deprecated` olarak durur: var olan kod derlenir, editör üstünü çizer.
- wasm'daki kaynak yolları derleyen makineyi göstermez (`--remap-path-prefix`); içindeki Rust kütüphanelerinin lisansları `pkg/THIRD-PARTY.txt`'tedir.

## Sınırlar
README'deki listeye bak. Örnekli yolda aynı geometrinin örnek sırası atomiktir: aynı geometrinin tam çakışan opak örnekleri titreyebilir. Kümeli yolda sıra sabittir.

## Gölge
- Gölge haritası, ikinci bir kamera gibi aynı yoldan geçer: GPU'da ayıklama → dolaylı çizim → kayıtlı `RenderBundle`. Gruplama anahtarı yalnız (yüz, maske dokusu, geometri); renkler gölgeyi bölmez.
- Bütün görünümler tek dizin tamponunu dilimlerle paylaşır (`LeanAlgo/Shadow.lean`: dilimler ayrık, yazmalar tampon içinde, ayıklama maliyeti = kirli görünüm × düğüm).
- Harita yalnız dünya, yapı, gölgeyi etkileyen malzeme ya da ışık matrisi değişince yeniden çizilir. Bir tek düğümün oynaması bütün görünümleri kirletir.
- Yönlü ışıklar `texture_depth_2d_array`, nokta ışıkları `texture_depth_cube_array`.
