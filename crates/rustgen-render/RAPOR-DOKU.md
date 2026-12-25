# Astra · Doku, saydamlık ve kayıtlı çizim

Doku dizilerini boyut, renk uzayı ve mip sayısına göre sayfaladım. Beş haritanın sayfa ve örnekleyici kümelerini tekilleştirdim. Katman ve UV dönüşümleri malzeme tamponunda. Mip düzeylerini GPU'da üretiyorum. Yeni doku eklendiğinde yalnız büyüyen sayfalar ve bunlara bağlı gruplar yenileniyor.

Basic ve Standard için harita, köşe rengi, düz gölgelendirme, maske ve saydamlık desteği ekledim. Saydamları küre merkezinin izdüşümündeki z değerine göre kararlı sıralayıp doğrusal RGBA16F hedefte karıştırıyorum. Opak ve maskeli gruplarda GPU ayıklama ve dolaylı çizim korunuyor. Çizimler tek bir `RenderBundle` içinde. Düğüm değişiklikleri geometri verisini yeniden yüklemiyor. Yeni bağımlılık veya isteğe bağlı WebGPU özelliği yok.

## Çalıştırılan denetimler

Depo kökünde `CARGO_TARGET_DIR=target/lane-render` ve `nice -n 15` kullandım. Varsayılan bağdaştırıcıyla tek test `GPU yok` paniği verdi. Tam paketi `VK_DRIVER_FILES=/usr/lib/chromium/vk_swiftshader_icd.json` ile SwiftShader Device (Subzero), Vulkan CPU üzerinde çalıştırdım.

| Komut | Sonuç |
|---|---|
| `cargo test -p rustgen-render --offline -j 6` | 23 GPU, 3 birim ve 3 WGSL testi geçti. Başarısız ya da atlanan test yok. |
| `cargo check -p rustgen-render --lib --target wasm32-unknown-unknown --offline` | Geçti |
| `cargo clippy -p rustgen-render --all-targets --offline` | Geçti |
| `cargo fmt -p rustgen-render -- --check` | Geçti |

Yerel tüm hedeflerde ve WASM kütüphanesinde Clippy'yi ayrıca `-D warnings` ile çalıştırdım. İkisi de geçti.

- Aynı boyutta 100 doku tek çizimde toplandı. İkinci boyutla çizim sayısı iki oldu.
- 2.000 geometride piksel denetimleri geçti ve görünür sayısı kamera hareketinden sonra da CPU ile eşleşti.
- 5.000 geometride ikinci karede `uploaded_bytes = 0` ve `bundle_recorded = false` ölçüldü. Renk değişikliği kaydı korudu, yüz ayarı değişikliği kaydı yeniledi. `draw_calls` yalnız sahne çizimlerini sayıyor.

## Farklar ve sınırlar

Çift yüzlü saydamlar r188 `Renderer.renderObject` sırasıyla çizilir: her nesnenin önce arka, sonra ön yüzü. Maskede eşik pozitifse eşit alfa da atılır. `opacity` yalnız Blend için kullanılır.

Eşit z değerlerinde çekirdeğin sunduğu düğüm sırası korunuyor. `set_parent` slotları yeniden sıralarsa çekirdek ilk ekleme sırasını ayrıca sunmuyor. Fiziksel GPU ve tarayıcıda WASM çalışması doğrulanmadı. Kayıt tekrarını test ettim, kare süresi ölçmedim.
