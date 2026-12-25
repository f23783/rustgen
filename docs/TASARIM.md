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

## Sınırlar
README'deki listeye bak. GPU atomikleri çizim sırasını sabitlemez: tam çakışan opak yüzeyler titreyebilir.

## Gölge
- Gölge haritası, ikinci bir kamera gibi aynı yoldan geçer: GPU'da ayıklama → dolaylı çizim → kayıtlı `RenderBundle`. Gruplama anahtarı yalnız (yüz, maske dokusu, geometri); renkler gölgeyi bölmez.
- Bütün görünümler tek dizin tamponunu dilimlerle paylaşır (`LeanAlgo/Shadow.lean`: dilimler ayrık, yazmalar tampon içinde, ayıklama maliyeti = kirli görünüm × düğüm).
- Harita yalnız dünya, yapı, gölgeyi etkileyen malzeme ya da ışık matrisi değişince yeniden çizilir. Bir tek düğümün oynaması bütün görünümleri kirletir.
- Yönlü ışıklar `texture_depth_2d_array`, nokta ışıkları `texture_depth_cube_array`.
