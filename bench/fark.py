"""İki ekran görüntüsünü karşılaştırır: python3 -I bench/fark.py three.png rustgen.png [fark.png]. Kaydırma çubuğu dışındaki ortak alan."""
import sys, numpy as np
from PIL import Image
a, b = (np.asarray(Image.open(p).convert('RGB')).astype(int) for p in sys.argv[1:3])
h, w = min(a.shape[0], b.shape[0], 700), min(a.shape[1], b.shape[1], 1280)
d = np.abs(a[:h, :w] - b[:h, :w]).max(2)
print(f"alan {w}x{h}  ortalama fark {d.mean():.3f}/255  >2: %{(d > 2).mean() * 100:.3f}  >16: %{(d > 16).mean() * 100:.3f}  en büyük {d.max()}")
if len(sys.argv) > 3: Image.fromarray(np.clip(d * 8, 0, 255).astype('uint8')).save(sys.argv[3])
