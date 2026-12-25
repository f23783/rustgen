# Çok geometri: performans teşhisi (2026-12-26)

RTX 4060 Laptop, Chromium 159 (Vulkan), 1280×720, Xvfb. Süreler ms, düşük iyi; aralıklar en az iki dönüşümlü koşunun en düşük ve en yüksek değeri.
Tek makine. Ölçüm sırasında kullanıcının tarayıcısı ve Discord açıktı; GPU saati sabitlenemedi (her koşunun ortanca saati çıktıda `saat_mhz`).

## Ölçü sözlüğü
- **cit2 / cit8**: en çok 2 / 8 kare uçuşta, her karenin GPU çiti beklenir. cit2, `bench/web/scene.js`'teki bugünkü kural.
- **toplu**: 100 kare gönder, yalnız sonda bekle.
- **sunum**: tuval sayfada, kareler `requestAnimationFrame` ile, vsync kapalı. Birleştirici dahil.
- **doku**: WebGPU motoru tuval yerine kalıcı bir dokuya çizer; tuval takası yok.
- **gpu**: `timestamp-query`, ilk geçişin başından son geçişin sonuna (WebGL: `EXT_disjoint_timer_query`).

## 1. Taban: ne GPU işi ne de (tek başına) çit; tuval takası
Temizle + tek üçgen:

| | cit2 | cit8 | sunum | gpu |
|---|---|---|---|---|
| WebGL, sayfaya eklenmemiş tuval | 0,14–0,38 | 0,07–0,30 | 1,12–1,41 | 0,003–0,006 |
| WebGPU, sayfaya eklenmemiş tuval | 1,52–3,02 | 1,34–2,70 | 2,03–2,68 | 0,004–0,012 |
| WebGPU, kendi dokusu | 0,15–0,30 | 0,07–0,12 | – | 0,008–0,011 |
| WebGL, her karede tampon değişimi (`transferToImageBitmap`) | 2,10–2,44 | 1,23–2,00 | – | 0,042 |
| WebGPU, her karede tampon değişimi | 2,73–3,19 | 2,74–3,29 | – | 0,010 |

Sayfaya eklenmemiş WebGL tuvali hiç takas yapmıyor; WebGPU'da her görevdeki `getCurrentTexture` yeni takas dokusu istiyor. README'deki karşılaştırma bu yüzden WebGPU aleyhine eşitsiz.
Uçuş sayısını 2'den 8'e çıkarmak tuvalli tabanı düşürmüyor.

muze-2000, hepsi dönüyor. "Takassız": rustgen dokuya, WebGL eklenmemiş tuvale.

| | takassız cit2 | takassız cit8 | sunum |
|---|---|---|---|
| gölgesiz rustgen | 0,51–0,73 | 0,38–0,56 | 2,68–3,83 |
| gölgesiz WebGL batched | 0,59–0,98 | 0,54–0,90 | 1,76–2,47 |
| güneş rustgen | 0,90–1,05 | 0,72–0,94 | 2,69–3,29 |
| güneş WebGL batched | 1,03–1,47 | 0,79–0,96 | 2,09–2,10 |
| nokta rustgen | 2,60–2,67 | 2,40–2,45 | 5,25–5,84 |
| nokta WebGL batched | 1,61–2,08 | 1,41–2,03 | 3,10–3,43 |

Hangi ölçü neyi söylüyor: takassız sütunlar yalnız motoru ölçer; gölgesiz ve güneşte rustgen geride değil, noktada geride.
**Kullanıcının gördüğüne en yakın olan sunum sütununda WebGL üçünde de önde.** WebGPU'nun sunum bedeli gerçek; rustgen'in çizim yolundan gelmiyor. Xvfb sunumu gerçek ekranla aynı olmayabilir.

**cit2'nin ikinci sorunu:** WebGPU'da iş hafifleyince süre ~1,2–1,5 ms'lik bir basamağa oturuyor. V3s, 1 görünüm, uçuş 1/2/3/4/8: 2,6 / 1,1–1,2 / 0,33 / 0,32 / 0,27 (gpu 0,22). V0 aynı sırayla: 3,0–3,3 / 0,44–0,63 / 0,44 / 0,44 / 0,40–0,44.
Yani cit2 hızlı yolu yavaş gösterebiliyor. Olası neden, Chromium GPU sürecinin çitleri zamanlayıcıyla yoklaması; kanıtlanmadı.

**WebGPU BatchedMesh'in eski gölge sayıları (muze) geçersiz:** gölge haritası her karede çizilmiyordu. Neden three.js değil, ölçüm döngüsü: three.js gölgeyi kare numarası başına bir kez yeniler, numarayı `requestAnimationFrame` artırır, döngü ise aynı rAF içinde birden çok kare çiziyordu. Düzeltme (Atlas): `renderer.frameAutoUpdate = false` ve çizim başına `renderer.updateFrame()`. Bu rapordaki WebGL ve rustgen sayıları etkilenmez.

## 2. 2000 çizimin maliyeti
Mikro deneme `deney.js`; geometri, doku ve düğümler muze-2000.glb'den. V0'ın 7 görünümü (cit8 2,4–3,0) gerçek rustgen nokta sahnesiyle (2,40–2,45) uyuşuyor. cit8:

| Deney | 1 görünüm | 7 görünüm |
|---|---|---|
| V0 bugünkü yol | 0,38–0,49 | 2,36–3,02 (bir koşuda 4,1) |
| V0b her şey ayıklanmış, 2000 boş çizim | 0,37–0,49 | 2,30–2,88 (bir koşuda 4,3) |
| V0d ayıklama var, çizim yok | 0,09–0,11 | 0,15–0,24 |
| V0:p kırpma 1×1, piksel işi yok | 0,37–0,46 | 2,30–2,89 |
| V0, `skip_validation` | – | 1,61–1,71 |
| V1a − V1: çizim başına `setVertexBuffer` | ~0 | ~0,2–0,4 |

- 7 görünümde darboğaz GPU değil: gpu 0,66–1,08, kare 2,4+. Kalanı GPU sürecinin CPU'su. Çizim başına ~0,17 µs × 14.000.
- (a) Dawn doğrulaması ~1,0 ms (%40). (b) Komutun kendisi + `setVertexBuffer` ~1,4 ms. (c) Boş çizim dolu çizim kadar pahalı; ayrıca GPU'da ~0,25–0,35 ms. (d) Compute 1 görünümde gpu 0,013, 7 görünümde ~0,11. (e) Köşe/piksel GPU'da kalıyor, kare süresini belirlemiyor.
- Bütün ayıklamaları tek compute geçişinde toplamak (V0t) kazandırmadı.

## 3. Yollar (muze-2000)
| Yol | cit8, 1 / 2 / 7 görünüm | gpu, 7 | sunum, 1 / 2 / 7 |
|---|---|---|---|
| V0 | 0,38–0,49 / 0,66–0,86 / 2,36–3,02 | 0,66–1,08 | 1,83–2,32 / 2,27–2,81 / 4,68–5,73 |
| V1 doğrudan, ayıklama yok | 0,30–0,52 / 0,47–0,60 / 0,72–0,90 | 0,71 | 1,67–2,19 / 1,88–2,27 / 2,45–3,51 |
| C1 CPU ayıklar, doğrudan çizer | 0,17–0,22 / 0,40–0,47 / 0,49–0,78 | 0,39–0,42 | 1,73–2,44 / 2,15–2,63 / 2,53–3,19 |
| V2.128 | 0,27–0,31 / 0,54–0,59 / 0,62–0,71 | 0,63–0,67 | 1,65–2,05 / 1,76–2,15 / 1,98–2,30 |
| V3 iki aşama, dolaylı dispatch (64) | 0,60–0,76 / – / 2,98–4,31 | 0,61–0,64 | – |
| **V3s.128 tek aşama** | **0,21–0,25 / 0,46–0,51 / 0,61–0,67** | 0,65 | **1,66–1,96 / 1,76–2,18 / 1,88–2,38** |
| V6 sabit indeks, ayıklama yok (64) | 0,35–0,39 / – / 1,25–1,37 | 1,26 | – |

- **`dispatchWorkgroupsIndirect` tuzak:** çağrı başına ~0,4 ms CPU. `skip_validation` ile yok oluyor (3,1–4,3 → 0,57–0,71). Kullanılmamalı.
- V3w (iki aşama, sabit sayılı dispatch) hızlı ama bazı turlarda GPU süresi 1,5–2 katına çıktı; neden bulunamadı. V3s'te görülmedi.
- Küme boyutu (V3s, 7 görünüm, cit8): 32 → 0,82–0,83; 64 → 0,64; 128 → 0,61–0,62; 256 → 0,62. Köşe kopyası 1,87 / 1,52 / 1,23 / 1,09.
- C1 bu sahnede çok iyi, ama 7 görünümde ana iş parçacığından 0,41–0,46 ms (JS) alıyor ve düğüm sayısıyla büyüyor.

Doğruluk: V0'a göre 6 gölge yüzünün 6,3 milyon pikselinde fark 0; renkte 2/255'i aşan piksel en çok 9 / 921.600. V2 ve V3'te küme sırası kareden kareye değiştiği için kesişen yüzeylerde beklenen bir fark. `dogrulama.jpg`: V0, V2, V3s, V3w.

## 4. Ters etki ve eşik
4 geometri × 50.000 örnek, matrisler sabit (`&sabit`), küme 64, cit8:

| | V0 | V2 | V3s |
|---|---|---|---|
| 1 görünüm | 0,70–0,71 | 1,27 (1,8×) | 0,86–0,87 (1,2×) |
| 2 görünüm | 2,11–2,21 | 3,62 (1,7×) | 2,51–2,52 (1,2×) |

Matrisler her karede yüklenince 2,4 MB'lık yükleme baskın ve sayılar gürültülü (1,7–3,4). V3s'in indeks tamponu burada 97 MB.

Eşik taraması: 352 üçgenli küreler, küme listesi geometriye göre sıralı, cit8 V0 / V3s:

| örnek/geometri | 20 bin düğüm, 1 gör. | 20 bin, 2 gör. | 4 bin, 1 gör. | 4 bin, 2 gör. |
|---|---|---|---|---|
| 10 | 0,54–0,55 / 0,76 | 1,59 / 2,27 | – | – |
| 5 (4 binde 4) | 0,65–0,76 / 0,90 | 1,67–1,75 / 2,55–2,59 | 0,23–0,25 / 0,18–0,20 | 0,37 / 0,49 |
| 2 | 1,63–1,87 / **1,21** | 3,46–3,52 / **2,91** | 0,34–0,37 / **0,27** | 0,62–0,71 / **0,55–0,61** |
| 1 | 3,41–3,48 / **1,39** | 7,20–8,05 / **3,25** | 0,62–0,71 / **0,32** | 1,16–1,20 / **0,68** |

Karışık kural gerekli. Geçiş 2 ile 4 örnek arasında; üçgenle yazınca grup başına ~700–1400. Üçgen sayısı ayrıca taranmadı.
Küme listesi düğüm sırasında kalırsa (`&karisik`) V3s belirgin yavaşlıyor: 5 örnek, 1 görünüm, 0,90 → 1,26.

## Sınırlar
- Mikro denemenin piksel shader'ı rustgen'inkinden hafif; gölge örneklemesi yok. Tek malzeme sınıfı, maske yok.
- Karma yol (aynı karede V0 + V3s) ölçülmedi; eşik iki yolun ayrı koşularından çıkarıldı.
- Tek GPU ve tek tarayıcı. AMD, Intel, Metal, Firefox ölçülmedi.
- Çizim doğrulaması tek kare (t = 0,2). Ham JSON çıktıları saklanmadı.

## Komutlar
```
cd bench/deney      # rustgen paketi donmuş kopyadan: PKG=/yol/pkg
nice -n 5 node kos.mjs 'taban.html?api=webgpu&hedef=doku&ucus=2,8&ms=500&kural=cit,toplu&gpu=1'
nice -n 5 node kos.mjs 'model-rustgen.html?engine=rustgen&mode=dynamic&model=muze-2000&hedef=doku&shadow=nokta&ucus=2,8&ms=500&gpu=1&kural=cit,toplu'
nice -n 5 node kos.mjs 'deney.html?gpu=1&sunum&gorunum=7&ms=250&tur=3&yol=V0,V0b,V1,C1,V2.128.8,V3s.128.8'
nice -n 5 node kos.mjs --bayrak=--enable-dawn-features=skip_validation 'deney.html?gpu=1&gorunum=7&ms=250&yol=V0,V3.64.7,V3s.64.7'
nice -n 5 node kos.mjs 'deney.html?gpu=1&sabit&sahne=ornek&n=20000&geo=10000&gorunum=1&ms=250&yol=V0,V3s.64.7'
nice -n 5 node kos.mjs --shot=/tmp/x 'deney.html?gorunum=7&dogrula&yol=V0,V2.128.8,V3s.128.8'
```
