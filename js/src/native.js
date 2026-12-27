// wasm modülü içe aktarma sırasında yüklenir; sınıflar bu yüzden `new` ile hemen kullanılabilir.
import init, * as api from '../pkg/rustgen_web.js';
const url = new URL('../pkg/rustgen_web_bg.wasm', import.meta.url), fs = 'node:fs';
export const { memory } = await init({ module_or_path: url.protocol === 'file:' ? process.getBuiltinModule(fs).readFileSync(url) : url });
export const { reserve, values_address, NativeClip, NativeMixer, NativeScene, NativeRenderer, GltfAsset, NativeImage, decode_image, decode_hdr } = api;
