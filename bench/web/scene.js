// Ortak sahne tarifi: bütün motorlar aynı sayı üretecinden aynı nesneleri alır.
export const W = 1280, H = 720, GEOMS = 4, MATS = 8;
export function rng(seed) { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; }
export function objects(n) {
  const r = rng(12345), side = Math.cbrt(n) * 3.0, out = new Float32Array(n * 8);
  for (let i = 0; i < n; i++) {
    const o = i * 8;
    out[o] = (r() - .5) * side; out[o + 1] = (r() - .5) * side; out[o + 2] = (r() - .5) * side;   // konum
    out[o + 3] = r() * 6.2831853; out[o + 4] = r() * 6.2831853;                                    // başlangıç açıları
    out[o + 5] = .5 + r();                                                                          // hız
    out[o + 6] = Math.floor(r() * GEOMS); out[o + 7] = Math.floor(r() * MATS);
  }
  return { data: out, side };
}
export const COLORS = [0xe6553d, 0xf2b134, 0x4fb286, 0x3d7ea6, 0x8e5ea2, 0xd9d9d9, 0x5c6b73, 0xc06c84];
export const ROUGH = [.2, .35, .5, .65, .8, .3, .45, .6], METAL = [0, 0, .5, 1, 0, 1, .5, 0];
export function cameraAt(t, side) { const a = t * .2; return [Math.sin(a) * side * .35, side * .1, Math.cos(a) * side * .35]; }

// GPU işinin bittiğini bildiren söz. WebGPU: onSubmittedWorkDone; WebGL: fenceSync yoklaması.
const ch = new MessageChannel(), q = []; ch.port1.onmessage = () => q.shift()?.();
const tick = () => new Promise(r => { q.push(r); ch.port2.postMessage(0); });
export const fence = (dev, gl) => dev ? () => dev.queue.onSubmittedWorkDone() : async () => { const s = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0); gl.flush(); while (gl.clientWaitSync(s, 0, 0) === gl.TIMEOUT_EXPIRED) await tick(); gl.deleteSync(s); };
// WebGPU tuvali, sayfaya eklenmemişken bile her görevde takas dokusu ayırır; eklenmemiş WebGL tuvali hiç takas yapmaz.
// Yalnız motoru ölçerken ikisini eşitlemek için WebGPU kareleri kalıcı bir dokuya çizilir (swap = false).
let swap = true;
if ('gpu' in navigator) {
  const P = GPUCanvasContext.prototype, conf = P.configure, cur = P.getCurrentTexture, own = new WeakMap(); P.configure = function (d) { own.set(this, { d }); return conf.call(this, d); };
  P.getCurrentTexture = function () { if (swap) return cur.call(this); const o = own.get(this), w = this.canvas.width, h = this.canvas.height; if (o.t?.width !== w || o.t?.height !== h) o.t = o.d.device.createTexture({ size: [w, h], format: o.d.format, usage: (o.d.usage ?? 16) | 16, viewFormats: o.d.viewFormats ?? [] }); return o.t; };
}
// cpu: ana iş parçacığının kare başına ortanca süresi.
// motor: tuval takası olmadan, en çok 8 kare uçuştayken ortalama kare süresi. Yalnız motorun hızı.
// sunum: tuval sayfada, kareler requestAnimationFrame ile, vsync ve kare sınırı kapalı. Kullanıcının gördüğüne en yakın olan.
export async function measure(draw, done, t00, canvas) {
  draw(0); await done(); const first = performance.now() - t00, quick = new URLSearchParams(location.search).has('hizli');   // hizli: yalnız görüntü için
  const raf = () => new Promise(requestAnimationFrame), cpu = []; let k = 1; swap = false;
  const run = async (ms, min, rec) => { const fly = [], t0 = performance.now(); let c = 0; while (performance.now() - t0 < ms || c < min) { const a = performance.now(); draw(k++ / 60); rec?.push(performance.now() - a); c++; fly.push(done()); if (fly.length >= 8) await fly.shift(); await tick(); } await Promise.all(fly); return (performance.now() - t0) / c; };
  await run(quick ? 100 : 900, 8); const motor = await run(quick ? 100 : 1500, 12, cpu);
  swap = true; document.body.append(canvas); for (let i = 0; i < 20; i++) { await raf(); draw(k++ / 60); }
  const t0 = performance.now(), T = quick ? 60 : 1500; let n = 0; const scpu = []; while (performance.now() - t0 < T || n < 12) { await raf(); const a = performance.now(); draw(k++ / 60); scpu.push(performance.now() - a); n++; } await done(); const sunum = (performance.now() - t0) / n;
  await raf(); draw(+(new URLSearchParams(location.search).get('an') ?? 1)); await done(); for (const c of [cpu, scpu]) c.sort((a, b) => a - b); const r = x => +x.toFixed(3);
  return { cpu: r(cpu[cpu.length >> 1]), motor: r(motor), sunum: r(sunum), sunumCpu: r(scpu[scpu.length >> 1]), samples: cpu.length, first: r(first) };
}
// Model sahneleri: ışık, kamera ve dönüş iki motorda aynı formülden gelir. side: kameranın gezdiği uzay.
const orbit = t => [Math.sin(t * .5) * 3, 1, 11.5];
export const MODEL = q => {
  const name = q.get('model'), k = +(name.match(/\d+$/)?.[0] ?? 0), side = Math.cbrt(k) * 3;
  if (k) return { name, side, ambient: .4, sun: 2.5, reach: side * .87, cam: t => cameraAt(t, side) };
  if (name === 'DamagedHelmet') return { name, side: 0, ambient: 0, sun: 2, reach: 2, cam: t => [Math.sin(t * .6) * 2.4, .5, Math.cos(t * .6) * 2.4] };
  if (name === 'ton') return { name, side: 0, ambient: 0, sun: 0, reach: 9, cam: () => [0, 0, 9] };
  if (name === 'metal') return { name, side: 0, ambient: 0, sun: 1, reach: 9, cam: orbit };
  return name === 'golge' ? { name, side: 0, ambient: .35, sun: 2.2, reach: 9, cam: t => [Math.sin(t * .5) * 6, 5, 10] } : { name, side: 0, ambient: 1, sun: 2, reach: 8, cam: orbit };
};
export const spin = (i, t) => t * (.5 + (i % 7) / 7);
// Gölge: 'gunes' | 'nokta' | 'ikisi'; '-tek' eki three.js'te haritayı bir kez çizdirir (durağan sahnede uzman ayarı).
// sun: [harita, bias, normalBias, radius, küre yarıçapı]; point: [x, y, z, şiddet, menzil, harita, bias, normalBias, radius, yakın]
export function SHADOW(q, reach) {
  const kind = q.get('shadow') ?? '', small = reach < 10; if (!kind) return null; if (!/^(gunes|nokta|ikisi)(-tek)?$/.test(kind)) throw Error('bilinmeyen gölge: ' + kind);
  return { once: kind.endsWith('-tek'),
    sun: kind.startsWith('nokta') ? null : [2048, -.0005, .02, 1.5, reach],
    point: kind.startsWith('gunes') ? null : small ? [1.5, 3.2, 1, 40, 14, 1024, -.001, .02, 2, .1] : [0, 0, 0, reach * reach * .4, reach, 1024, -.001, .02, 2, .1] };
}
export function threeShadow(T, r, scene, sun, meshes, cfg) {
  if (!cfg) return; r.shadowMap.enabled = true; for (const m of meshes) m.castShadow = m.receiveShadow = true; const lights = [];
  const set = (l, [map, bias, nb, rad]) => { l.castShadow = true; l.shadow.mapSize.set(map, map); Object.assign(l.shadow, { bias, normalBias: nb, radius: rad }); lights.push(l); };
  if (cfg.sun) { const R = cfg.sun[4], c = sun.shadow.camera; sun.position.set(3, 5, 2).normalize().multiplyScalar(2 * R); Object.assign(c, { left: -R, right: R, top: R, bottom: -R, near: R, far: 3 * R }); c.updateProjectionMatrix(); set(sun, cfg.sun); }
  if (cfg.point) { const [x, y, z, i, d, ...rest] = cfg.point, l = new T.PointLight(0xffffff, i, d); l.position.set(x, y, z); l.shadow.camera.near = rest[4]; l.shadow.camera.far = d; l.shadow.camera.updateProjectionMatrix(); set(l, rest); scene.add(l); }
  if (cfg.once) return () => { for (const l of lights) l.shadow.autoUpdate = false; };
}
// Ortam haritası: 'isik' yalnız aydınlatır, 'arka' arka planda da görünür, 'bulanik' arka planı bulanık; '-don' eki ikisini de döndürür.
// light: [şiddet, x, y, z açıları (XYZ sırası)]; back: aynısı + bulanıklık
export function ENV(q) {
  const kind = q.get('ortam') ?? ''; if (!kind) return null; if (!/^(isik|arka|bulanik)(-don)?$/.test(kind)) throw Error('bilinmeyen ortam: ' + kind); const rot = kind.endsWith('-don') ? [.3, 1.1, -.2] : [0, 0, 0];
  return { light: [.8, ...rot], back: kind.startsWith('isik') ? [] : [1, ...rot, kind.startsWith('bulanik') ? .4 : 0] };
}
export async function threeEnv(T, scene, cfg) {
  if (!cfg) return; const { HDRLoader } = T.HDRLoader ? T : await import('three/addons/loaders/HDRLoader.js'), t = await new HDRLoader().loadAsync('/cevre.hdr'); t.mapping = T.EquirectangularReflectionMapping;
  const [i, ...r] = cfg.light; scene.environment = t; scene.environmentIntensity = i; scene.environmentRotation.set(...r);
  if (cfg.back.length) { const [b, x, y, z, blur] = cfg.back; scene.background = t; scene.backgroundIntensity = b; scene.backgroundRotation.set(x, y, z); scene.backgroundBlurriness = blur; }
}
// Ton eşleme: '<ad>[-<pozlama>]', ör. 'aces-1.5'. Sayılar three.js sabitleri.
export function TONE(q) {
  const s = q.get('ton') ?? ''; if (!s) return null; const i = s.indexOf('-'), name = i < 0 ? s : s.slice(0, i), exposure = i < 0 ? 1 : parseFloat(s.slice(i + 1));   // yalnız ilk tire ayraç: 'aces-1e-3'
  const mode = { yok: 0, linear: 1, reinhard: 2, cineon: 3, aces: 4, agx: 6, neutral: 7 }[name]; if (mode === undefined) throw Error('bilinmeyen ton: ' + name); if (!Number.isFinite(exposure)) throw Error('bozuk pozlama: ' + s);
  return [mode, exposure];
}
export const threeTone = (r, cfg) => { if (cfg) [r.toneMapping, r.toneMappingExposure] = cfg; };
// 'rustgen-js': three.js sayfası olduğu gibi, yalnız modül farklı.
export const threeModule = engine => import(engine === 'rustgen-js' ? '/js/index.js' : engine.startsWith('webgpu') ? 'three/webgpu' : 'three');
/** Çizicinin GPU aygıtını yakalar; doğrulama hatası olursa window.GPUERR dolar. */
export function catchDevice() { const out = {}; if ('gpu' in navigator) { const rd = GPUAdapter.prototype.requestDevice; GPUAdapter.prototype.requestDevice = async function (...a) { out.dev = await rd.apply(this, a); out.dev.addEventListener('uncapturederror', e => { window.GPUERR ??= e.error.message; }); return out.dev; }; } return out; }
