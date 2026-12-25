# ucgen — tasarım

three.js'in sahne modelini (Scene, Mesh, Material, Camera) Rust'ta, GPU'nun yönettiği bir çiziciyle sunar.
Tarayıcıda WebGPU (wasm), masaüstünde Vulkan/Metal/DX12.

## Neden hızlı olmalı
three.js her karede her nesne için ayrı iş yapar: matris bileşimi, görünürlük testi, sıralama, uniform yükleme, çizim çağrısı.
Maliyet nesne sayısıyla büyür. ucgen'de:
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
