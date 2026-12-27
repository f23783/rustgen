# İnceleme: JavaScript API'si (rustgen v0.7)
Salt okunur. Dosya değiştirme, GPU ve tarayıcı kullanma (aynı anda hız ölçülüyor). `node --test js/test/*.test.js` serbest (wasm derli: `js/pkg`), kendi denemelerini `node -e` ile yapabilirsin; geçici dosya gerekirse yalnız `.tools/tmp/`.
Bak: `js/src/*.js`, `js/index.js`, `js/vendor.mjs`, `crates/rustgen-web/src/{api,lib}.rs`, `git diff crates/rustgen-core crates/rustgen-gltf`. `js/three/` three.js'in değiştirilmemiş kopyasıdır, inceleme dışı.
Beklenen: three.js r188 adları ve davranışı; `import * as THREE from 'three'` yerine geçer. Hakem kaynak: `bench/web/node_modules/three/src`.
Bilinçli farklar (bulgu değil): tuval hep opak, BackSide yok, `matrixWorld` her okumada güncel, saydamlar derinliğe yazmaz, tek malzemeli mesh, desteklenmeyen özellik bir kez uyarır, ortam haritaları bırakılmaz.
Zaten doğrulandı: 12 sahne + 4 canlı düzenleme evresi three.js WebGPU ile piksel eş, rastgele ağaç/dönüşüm testleri.
Ara, gerçek hata:
1. `bridge.js` durum makinesi: aynı karede ekle/sil/taşı/dispose/malzeme değiştir karışımları, iki sahne, `needRoot`, uses/doomed sayaçları (sızıntı, erken bırakma, çift bırakma), bir kaynak yüklemesi hata atarsa sonraki karede kalan durum, `sync` ortasında istisna.
2. wasm belleği: `stage` görünümleri bellek büyüyünce kopar mı (her yazmadan önce tazeleniyor mu), `remove`/`add` sonrası okuma.
3. `node.js`: Euler/Quaternion tembel eşlemesi, `copy`/`clone`, `matrix` elle yazma, NaN, paylaşılan parça.
4. `materials.js`/doku: `needsUpdate`, `source` paylaşımı, `clone`, aynı dokunun birden çok yuvada kullanımı, birleşik pürüz-metal dokusunun ömrü ve bayatlaması, uv dönüşümü.
5. `loaders.js`: hata yolları, `LoadingManager` sayaçları, göreli adresler ve URI kodlaması (`%20`), çok parçalı mesh, wasm nesnelerinin erken `free` edilmesi.
6. `renderer.js`: init yarışları, dispose sonrası, setAnimationLoop değişimi, boyut 0, birden çok sahne/kamera; `api.rs`: JS'ten gelen bozuk girdinin panik yaratması (panik wasm modülünü kullanılmaz bırakır), `sin_cos` doğruluğu.
7. three.js uyumsuzluğu: yaygın kodun sessizce yanlış çalışacağı yerler.
Her bulgu: dosya:satır, somut tetikleyen kod → yanlış sonuç (mümkünse `node -e` ile kanıtla), önem (yüksek/orta/düşük), önerilen düzeltme. Emin olmadığını öyle işaretle. Üslup yorumu yazma.
