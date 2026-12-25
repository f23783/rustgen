# Astra · rustgen-gltf

Genel imzalar ve bağımlılıklar korunarak GLB ve JSON yükleme tamamlandı. Yükleyici veri URI'lerini, model klasöründeki dış kaynakları, sparse ve stride verisini, normalize bileşenleri ve üçgen dönüşümlerini işliyor. Etkin sahnenin kaynaklarını doğruladıktan sonra sahneye ekliyor. Geometri ve malzeme çeşitlerini yeniden kullanıyor. Aynı görüntüden üretilen dokular RGBA verisini paylaşıyor. Kamera ve ışıklar dünya dönüşümünden hesaplanıyor.

## Çalıştırılan sınamalar

`CARGO_TARGET_DIR=target/lane-gltf nice -n 15 cargo test -p rustgen-gltf --offline -j 6` çıktısı

```text
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
```

`--no-default-features` ile test çıktısı

```text
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
```

`--nocapture` ile ölçülen süre `3000 bozulma: 87.84939ms`. Sabit tohumlu denemelerde panik olmadı. Hata dönen denemelerde sahne sayıları değişmedi. Testler ayrıca PNG/JPEG çözmeyi, klasör dışına çıkan sembolik bağlantıyı, 10.000 düğümlük zinciri ve geçersiz ikinci primitive sonrasında sahnenin korunmasını kapsıyor.

`cargo fmt -p rustgen-gltf --check` geçti. `cargo clippy -p rustgen-gltf --all-targets` her iki özellik ayarında da `-D warnings` ile temiz. `cargo check -p rustgen-gltf --no-default-features` ve `--target wasm32-unknown-unknown` kontrolleri geçti. Wasm hedefi iki özellik ayarında da derlendi. Testler yerel hedefte çalıştı.

## three.js r188 ile bilinen farklar

- UV dönüşümü glTF standardının sırasıyladır (öteleme · döndürme · ölçek), r188 `GLTFLoader` ile aynı.
- Görev gereği noktalar, çizgiler, morph, skin, animasyon, spot ışık ve ortografik kamera uyarıyla atlanıyor. Skin içeren mesh bağlama duruşunda kalıyor. Desteklenmeyen zorunlu eklentiler yüklemeyi durduruyor.
- Bellek koruması için geometriye ve sıkıştırılmış görüntülere ayrı ayrı 256 MiB sınır kondu. Yerleşik çözücüde kenar sınırı 16.384 piksel, `load_file` için toplam RGBA sınırı 256 MiB. Tabansız erişimci başına eleman sayısı ve içe aktarılan düğüm sayısı ayrı ayrı 1.048.576 ile sınırlı. Tekil düğüm matrisleri reddediliyor.
