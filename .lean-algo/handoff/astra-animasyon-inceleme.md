# İnceleme: animasyon ve iskelet (rustgen v0.8)
Salt okunur. Dosya değiştirme, GPU ve tarayıcı kullanma. `cd js && node --test test/*.test.js` ve `node -e` serbest (wasm derli: `js/pkg`); geçici dosya yalnız `.tools/tmp/`.
Bak: `git diff HEAD` + yeni dosyalar: `crates/rustgen-core/src/{animation,skin,trig}.rs`, `crates/rustgen-gltf/src/animation.rs`, `crates/rustgen-web/src/api.rs`, `js/src/{animation,skinning,stage,bridge,node,loaders}.js`, `crates/rustgen-render/src/skin.rs` ve shader'ları. `js/three/` değiştirilmemiş kopyadır.
Hakem: `bench/web/node_modules/three/src` ve `examples/jsm/loaders/GLTFLoader.js` (r188).
Zaten doğrulandı: 12 tohum × 250 adım rastgele eylem dizisi (duruş, olay, dünya matrisi) three.js ile aynı; 9 kalabalık sahnesi piksel eş; çizici testleri.
Bilinçli farklar (bulgu değil): bağlama kipi yalnız Attached, morph yok, SkeletonHelper yok, ağırlığı sıfır dönüşte three.js'in ± işaret salınımı taklit edilmez, kemiği başka karıştırıcının sahiplendiği iz JS yolundan gider.
Ara, gerçek hata:
1. Tembel çekme (`_driver`, `_seen`, `epoch`, `_pull`): hangi okuma ya da yazma yolu bayat değer görür ya da elle yazılanı kaybeder? `copy`, `clone`, `attach`, `lookAt`, `matrixAutoUpdate=false`, `Bridge.retire`, iki sahne, aynı karede ekle/sil/oynat/durdur, durdurunca özgün değere dönüş, `uncacheRoot`, karıştırıcının bırakılması, `owners` haritası.
2. Ara bellek: `stage()` doldurulurken araya giren çağrı (`_pull`, `matrixWorld`, wasm büyümesi, istisna) içeriği bozar mı? `Stage` iç içe alınırsa ne olur? `values()` görünümü.
3. `animation.rs`: imleç, yinelenen/tek anahtar, `t` NaN/∞/negatif, `CubicSpline`, ağırlık toplamı, ek katman, silinen eylem numarasının yeniden kullanımı, klip paylaşımı ile imleçlerin ayrılığı, slerp doğruluğu ve işaret.
4. Klip derleme önbelleği: iz dizisi yerinde değiştirilirse (`subclip`, `trim`, `optimize`, `makeClipAdditive`), aynı klip iki kökte, eksik düğüm, yinelenen ad, `.bones[x]`, `AnimationObjectGroup`.
5. İskelet kaydı: sayaçlar, kemik silme/ekleme, iskeleti paylaşan mesh'ler, bağlama matrisi değişimi, `skeleton.bones` sonradan değişmesi, sahnede olmayan kemik, 65535'ten büyük kemik sırası, iskeletsiz geometri, numara yeniden kullanımı.
6. glTF: bozuk girdide panik ya da kısmi yükleme, ad üretimi (three.js `createUniqueName`), kemik olan mesh düğümü, birden çok iskelet, sparse/normalize edilmiş animasyon çıktıları, ters bağlama eksikliği.
7. Çizici: GPU tampon ömrü (her yapı değişikliğinde yeni tampon: tarayıcıda çöp birikir mi), boş iskelet, sınır küresi, gölge/saydam yol, `changes.world` olmadan gereken yeniden hesap.
8. Sızıntı: karıştırıcı, klip, iskelet ve sahne bırakıldığında JS↔wasm döngüsü.
Her bulgu: dosya:satır, en küçük tetikleyici (mümkünse `node -e` kanıtı), önem (yüksek/orta/düşük), önerilen düzeltme. Emin olmadığını işaretle. Üslup yorumu yazma.
