# Toplu sahne değişikliği (v0.7)
Birim: düğüm ziyareti. İspat: `LeanAlgo/Batch.lean`, `sorry` yok.
| İş | Tek tek | Toplu |
|---|---|---|
| k ağaç silme | k·n (`oneByOne_cost`) | n (`sweep_cost`), doğruluk `sweep_correct` |
| k ebeveyn değiştirme | en çok k·n | derinlik yürüyüşleri toplam ≤ n (`walks_linear`, üst sınır) + sabit sayıda doğrusal geçiş |
| k görünürlük değiştirme | k·n | kare başına bir geçiş, n |

Literatür: Pearce & Kelly (devingen topolojik sıra) yalnız etkilenen bölgeyi düzeltir. Burada yapı değişince çizici bütün düğümleri yeniden yükler (O(n)), bu yüzden bölgesel düzeltme sıralamayı kısaltsa da kareyi asimptotik olarak kısaltmaz; doğrusal toplu geçiş seçildi.
Kaynaklar: https://whileydave.com/publications/PK10_ACSC_preprint.pdf · https://arxiv.org/pdf/0803.0792
