# Morph hedefleri (v0.9)
İspat: `LeanAlgo/Morph.lean`, `sorry` yok. Sayılan: köşe başına grafik belleğinden okunan 32 bitlik sözcük. T hedef, s kayma genişliği (3, 6, 10), A ağırlığı ≠ 0, N(v) o köşeyi oynatan hedefler.
| Aday | Okuma / köşe | Bellek | Sonuç |
|---|---|---|---|
| three.js r188 | T + (konumda 4, normalle 8, renkle 12) × \|A\| (`three`) | V·T·32 bayt | başvuru |
| Etkin liste, yoğun kayma | (2+s)\|A\| | V·T·24 | seyrek yüzde boşuna \|A\| okuma |
| Köşe başına seyrek liste | 2\|N(v)\| + s\|A ∩ N(v)\| | nnz·28 | çok hedef, az etkin: boşuna \|N\| okuma |
| **Bit haritası kesişimi** | **5 + 3⌈T/32⌉ + (1+s)\|A ∩ N(v)\|** (`run_cost`) | nnz·24 + V·⌈T/32⌉·8 | seçildi: T ≥ 8'de hiç three.js'ten çok değil (`run_le_three`), altında en çok 7 sözcük fazla, kesişimin her elemanı zorunlu (`needed`) |
| Compute ile önceden hesap | aynı toplam, kare başına bir kez | + V·24 bayt **kopya başına** | örnekli çizimi böler, elenen kopyayı da hesaplar; reddedildi |

- Toplama sırası three.js'inkiyle aynı (artan hedef): göreli hedefte sonuç bit bit aynı olmalı. Mutlak hedefler yüklerken kaymaya çevrilir.
- Görünürlük: yarıçap + Σ|wᵢ|·mᵢ (`displaced_within`, tam sayıda) + f32 yuvarlama payı (`reach_covers_rounding` testi). three.js küreyi ağırlıktan bağımsız, her hedefi tam ağırlıkta sayarak kurar.
- CPU: değişen mesh başına T ağırlık + ⌈T/32⌉ harita sözcüğü.

Kaynaklar: https://docs.vulkan.org/tutorial/latest/Advanced_glTF/Morph_Targets_Facial_Animation/04_conclusion.html (darboğaz bellek, etkin olmayan hedefi atla) · https://developer.download.nvidia.com/SDK/10.5/direct3d/Source/GPUBlendShapes/doc/GPUBlendShapes.pdf (etkin dizin listesi) · https://arxiv.org/html/2406.11597v2 (yüz hedefleri seyrektir) · https://gist.github.com/d4rkc0d3r/f77c1e96d4aeefd0d1eaf13fb096a2de (compute yolunda kopya ve geçiş bedeli baskın)
