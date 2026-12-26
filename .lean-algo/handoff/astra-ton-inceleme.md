# İnceleme: ton eşleme (rustgen v0.6)
Salt okunur inceleme. Dosya değiştirme, `cargo`/`node` çalıştırma, GPU kullanma (aynı anda hız ölçülüyor). Git'te yalnız `git diff`, `git show`, `git log`.
Bak: `git diff` (çalışma ağacı, 16cc503'e göre) ve değişen dosyaların tamamı.
Kaynak: `bench/web/node_modules/three/src/nodes/display/{ToneMappingFunctions,RenderOutputNode}.js`, `renderers/common/Renderer.js`.
Beklenen davranış: three.js r188 `WebGPURenderer` + `renderer.toneMapping` / `toneMappingExposure`, arka plan rengi ve gökyüzü dahil. Opak karede eğri doğrudan parça gölgelendiricisinde, saydam karede ekran geçişinde uygulanır.
Zaten doğrulandı: altı eğri × üç sahne piksel eşliği, testler, clippy.
Ara: gerçek hata. Özellikle (1) bağlama grubu/uniform ömrü: `Composite` `buffers.frame`'i tutuyor; tampon hiç değişiyor mu, (2) gölge kameralarının `Frame` sözcüklerini yeniden kullanması, (3) Frame'in WGSL/Rust yerleşimi, (4) yarım kesinlik, sonsuz, NaN, negatif, sıfır/negatif/NaN pozlama, (5) sRGB biçimli hedef, (6) saydam ↔ opak kare geçişi, (7) web bağlayıcısı ve `run.mjs` ayrıştırması, (8) testlerin kaçırdığı şeyler.
Rapor: her bulgu için dosya:satır, somut tetikleyen girdi → yanlış sonuç, önem (yüksek/orta/düşük), önerilen düzeltme. Emin olmadığını öyle işaretle. Bulgu yoksa öyle yaz; üslup yorumu yazma.
