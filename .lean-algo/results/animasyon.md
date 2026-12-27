# Animasyon ve iskelet (v0.8)
İspat: `LeanAlgo/Anim.lean`, `sorry` yok.
| Soru | Karar | Bedel |
|---|---|---|
| Karede anahtar arama | imleç ileri yürür (`advance_correct`), geri atlamada ikili arama | bütün oynatma ≤ anahtar sayısı (`play_linear`); three.js aynı imleci **kanal başına** tutar |
| Kanal sayısı | zaman dizisi aynı olan kanallar bir küme: tek arama, bitişik değer satırı | küme × arama (`shared_search`) |
| Dönüş ara değeri | three.js `slerpFlat` ile aynı formül ve 0,9995 eşiği; sin/acos çokterimli | kanal başına sabit |
| Kemik matrisi | GPU'da: dünya matrisi zaten orada | CPU 0; compute, kemik başına bir çarpım |
| Görünürlük | kemik başına bağlama uzayı küresi → dünya kutusu birleşimi; ağırlıklı ortalama aralıktan çıkamaz (`blend_in_range`) | iskeletli mesh × kemik |

Alt sınır: her kemik kanalı her karede en az bir kez okunur ve yazılır; kare bedeli kanal sayısında zaten doğrusal, kazanç sabit çarpandadır (satır düzeni, arama paylaşımı, JS nesnesi yok).
Kaynaklar: https://zeux.io/2015/07/23/approximating-slerp/ · https://zeux.io/2016/05/05/optimizing-slerp/ · https://cesium.com/blog/2014/01/09/a-fast-algorithm-for-computing-slerp/ (Eberly). Yaklaşık slerp yerine three.js'in formülü seçildi: piksel eşliği aynı eşik davranışını ister.
