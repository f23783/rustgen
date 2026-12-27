// wasm modülü içe aktarma sırasında yüklenir; sınıflar bu yüzden `new` ile hemen kullanılabilir.
import init, * as api from '../pkg/rustgen_web.js';
const url = new URL('../pkg/rustgen_web_bg.wasm', import.meta.url), fs = 'node:fs';
/** Paketleyici dosyayı taşımadıysa sunucu çoğu zaman 404 yerine index.html döndürür; ne yapılacağını söyle. */
async function download() {
  const r = await fetch(url); if (r.ok && !/html/.test(r.headers.get('content-type') ?? '')) return r;
  throw Error(`rustgen: wasm dosyası ${url} adresinde yok. Vite 7 ve öncesinde vite.config'e optimizeDeps: { exclude: ['rustgen', 'three'] } ekle; başka paketleyicide pkg/rustgen_web_bg.wasm dosyasını bu adrese kopyala.`);
}
export const { memory } = await init({ module_or_path: url.protocol === 'file:' ? process.getBuiltinModule(fs).readFileSync(url) : download() });
export const { reserve, values_address, NativeClip, NativeMixer, NativeScene, NativeRenderer, GltfAsset, NativeImage, decode_image, decode_hdr } = api;
