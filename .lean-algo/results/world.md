# Dünya matrisi yayılımı — denetim (2026-12-25)
- Seçilen: topolojik dizide tek geçiş. Her etkilenen düğüm en az bir kez hesaplanmak zorunda olduğundan bileşim sayısı en azdır.
- İspat: `World.pass_correct`, `World.pass_cost` (tam formül). `Layout.disjoint`, `Layout.in_bounds`.
- İşlem sayısı: 4 boyutta sapma 0.
- Süre modeli `t = k·C + b`: FAIL (%5,6 / %9,5 / %20). Açıklama (ölçümle tutarlı, profille kanıtlanmadı):
  - Kirlilik taraması bütün n düğümü gezer, model yalnız bileşimi sayar. `t = 7,97·C + 0,34·n` 10 bin ve 100 bini birlikte açıklar.
  - 1 milyon düğümde diziler ~110 MB, L3 16 MB; işlem başına süre 8,6 ns'den 11,7 ns'ye çıkıyor.
- Karar: kod modelle aynı, kabul.
- Bilinen risk: iki çizim arasında `update()` iki kez çağrılırsa ilk çağrının `dirty_ranges`'i kaybolur.
