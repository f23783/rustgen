# Astra — rustgen-render teslim raporu

wgpu 31 çizicisini, A1 grup yerleşimini, GPU küre elemesini, dolaylı çizimi ve görünürlük sayacının geri okunmasını uyguladım. Basic ve Standard gölgelendirmesine üç ışık türünü, sRGB çıkışını ve three.js r188 DFG tablosuyla çoklu saçılım düzeltmesini ekledim. Tabloyla birlikte three.js lisansı da yer alıyor. Yeni bağımlılık eklemedim.

## Çalıştırılan denetimler

Cargo komutlarını depo kökünde `CARGO_TARGET_DIR=target/lane-render nice -n 15 cargo` ile, `--offline -j 6` seçenekleriyle çalıştırdım.

| Denetim | Sonuç |
|---|---|
| `check -p rustgen-render --all-targets` | `Finished dev profile`, uyarı yok |
| `check -p rustgen-render --lib --target wasm32-unknown-unknown` | `Finished dev profile`, uyarı yok |
| Her iki hedef için `clippy` ve `-- -D warnings` | İkisi de geçti |
| `cargo fmt -p rustgen-render -- --check` | Çıkış kodu 0 |
| Birim testleri | `2 passed; 0 failed` |
| Naga WGSL ayrıştırma ve doğrulama | `2 passed; 0 failed` |
| GPU testleri, SwiftShader Vulkan | `7 passed; 0 failed` |

Varsayılan bağdaştırıcıyla yedi GPU testi de beklendiği gibi `GPU yok` paniği verdi. Ardından `VK_DRIVER_FILES=/usr/lib/chromium/vk_swiftshader_icd.json` ile testleri ve örneği çalıştırdım. Bildirilen aygıt `SwiftShader Device (Subzero) (Vulkan, Cpu)` idi. Fiziksel GPU ve tarayıcıda WASM çalışması doğrulanmadı.

20.000 mesh ve beş kamerada GPU sayacı CPU küre testiyle eşleşti. Aynı geometriye sahip 1.000 farklı malzeme tek çizim üretti. Değişmeyen karede 0, tek düğüm hareketinde 48 bayt yüklendi. `uploaded_bytes` sahne yüklemelerini sayar. Sabit kare verisi ve GPU içi kopyalar hariçtir.

## Görüntü karşılaştırması ve sapma

`run --release -p rustgen-render --example shot -- 1000 1 target/lane-render/shot-release.png` çıktısı

```text
FrameStats { draw_calls: 4, uploaded_bytes: 91216, nodes: 1000 }
```

Yerel three.js r188 WebGPURenderer ile Deno WebGPU OffscreenCanvas üzerinde aynı dinamik sahneyi, aynı SwiftShader sürücüsüyle çizdim. 1280×720 görüntülerin tüm RGB kanallarını karşılaştırdım.

| Nesne | t | Birebir aynı piksel | Herhangi bir kanalda 2/255 sınırını aşan piksel | En büyük fark |
|---:|---:|---:|---:|---:|
| 100 | 0 | 921.304 | 0 | 1/255 |
| 1.000 | 1 | 921.536 | 2 | 112/255 |
| 10.000 | 1 | 921.269 | 11 | 189/255 |

**Piksel başına tolerans iki büyük sahnede tam sağlanmadı.** 1.000 nesnelik örnekte iki fark da nesne kenarında, (317, 680) ve (1237, 692) konumlarında. Kenar piksellerini ölçümden çıkarmadım. 65.535 çalışma grubu sınırındaki 2B dağıtım hesabını birim testiyle doğruladım. Milyonlarca düğümlük GPU çalıştırması yapmadım.
