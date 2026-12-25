# Astra · rustgen-core teslim raporu

Sahne, geometri, kamera ve malzeme iskeletlerinin tümünü tamamladım. Genel imzalar, alan adları ve `repr(C)` düzenleri korundu. Yeni bağımlılık eklemedim.

`Scene::update` kirli düğüm yoksa sabit zamanda dönüyor. Aksi halde dünya matrislerini ve değişen aralıkları tek ileri geçişte yazıyor. Taşıma gerektiğinde kararlı sayma sıralaması kullanıyor. Silme, alt ağacı işaretleyip dizileri aynı geçişte sıkıştırıyor.

## Doğrulama

`CARGO_TARGET_DIR=target/lane-core nice -n 15 cargo test -p rustgen-core --offline -j 6` ile 10 test geçti. Aşağıdaki satırlar sırasıyla sahne, kamera ve malzeme, geometri testlerinin çıktılarıdır.

```text
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.51s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

- Sabit tohumlu 12.000 işlemde her güncelleme özyinelemeli referansla karşılaştırıldı. Ayrıca 100.000 düğümlük zincir ve 63/64 slotluk boşluk sınırı geçti.
- Yerel three.js ile altı üreteçten sekiz örnek karşılaştırıldı. İndeksler eşleşti. Konum, normal, UV ve kapsayan kürenin f32 değerlerinde en büyük mutlak fark 0 çıktı.
- `cargo fmt` denetimi ve tüm hedeflerde `cargo clippy --all-targets --all-features -- -D warnings` geçti. Kaynaklarda eksik uygulama kalmadı.
- `wasm32-unknown-unknown` için `+simd128` ile optimize derleme geçti. `Scene::update` çıktısında `f32x4.mul`, `f32x4.add` ve `v128.store` komutları görüldü.

## Ölçüm

`CARGO_TARGET_DIR=target/lane-core nice -n 15 cargo bench -p rustgen-core --features ops-counter --offline -j 6` derleme dahil 2,953 saniyede tamamlandı. Her boyutta bir ısınma ve dokuz ölçüm yapıldı. Süre yalnızca `update` çağrısını kapsıyor.

```jsonl
{"n":1000,"ops":100,"ns":1292}
{"n":10000,"ops":3331,"ns":44574}
{"n":100000,"ops":56034,"ns":520020}
{"n":1000000,"ops":712682,"ns":8275994}
```

```text
Düz 100000, hepsi kirli: ortanca 0.547862 ms
```

Dört işlem sayısı da tahminlerle birebir eşleşti. Düz sahnede 2 ms hedefi karşılandı.

## Sapmalar ve kapsam

Belirtilen algoritmalardan sapma yok. Ölçüm çıktısının yalnızca JSON satırları içermesi için paketin varsayılan kütüphane kıyaslamasını kapattım. Süreler yerel x86_64 çalıştırmasına ait. WebAssembly için çalışma süresi ölçmedim.
