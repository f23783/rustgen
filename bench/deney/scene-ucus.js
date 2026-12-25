// bench/web/scene.js'in aynısı; yalnız `measure` değişir. ?ucus=2,3,4,8 : uçuştaki kare sayıları. ?kural=cit,toplu,sunum
// cit  : özgün kural. Her karenin çiti beklenir, en çok K kare uçuşta. WebGL çiti clientWaitSync ile dönerek yoklanır, WebGPU'nunki söz (promise).
// toplu: her turda 100 kare gönder, yalnız sonda bekle. Çit gecikmesi 100 kareye dağılır: sürekli akış hızı.
// sunum: tuval sayfaya eklenir, kareler requestAnimationFrame ile çizilir; iki API de gerçekten sunar (vsync kapalı, Xvfb).
// ?hedef=doku: WebGPU'da getCurrentTexture kalıcı bir dokuya çevrilir. Sayfaya eklenmemiş WebGL tuvali hiç takas yapmaz,
//   WebGPU tuvali ise her görevde yeni takas dokusu ayırır; bu seçenek ikisini eşitler (sunum hariç, yalnız motor).
// ?gpu=1: ayrıca GPU süresi (WebGPU timestamp-query, WebGL EXT_disjoint_timer_query), kareler teker teker ve 2 uçuşta.
export * from './scene-asil.js'; import { fence as asil } from './scene-asil.js';
const q = new URLSearchParams(location.search), wantGpu = q.has('gpu'); let dev = null, gl = null, ts = null, sayac = null; const izler = [];
if (wantGpu && 'gpu' in navigator) {
  const rd = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (d = {}) { const x = await rd.call(this, { ...d, requiredFeatures: [...new Set([...(d.requiredFeatures ?? []), 'timestamp-query'])] }); x.addEventListener('uncapturederror', e => { window.GPUHATA ??= e.error.message; }); ts = { set: x.createQuerySet({ type: 'timestamp', count: 128 }), n: 0, on: false }; return x; };
  for (const k of ['beginRenderPass', 'beginComputePass']) { const f = GPUCommandEncoder.prototype[k]; GPUCommandEncoder.prototype[k] = function (d = {}) { if (sayac) sayac.push(d.colorAttachments?.[0] ? 'renk' : k === 'beginRenderPass' ? 'derinlik' : 'hesap'); if (ts?.on && ts.n < 126) { d = { ...d, timestampWrites: { querySet: ts.set, beginningOfPassWriteIndex: ts.n, endOfPassWriteIndex: ts.n + 1 } }; ts.n += 2; } return f.call(this, d); }; }
}
if (q.get('hedef') === 'doku' && 'gpu' in navigator) {
  const P = GPUCanvasContext.prototype, cf = P.configure, own = new WeakMap(); P.configure = function (d) { own.set(this, { d }); return cf.call(this, d); };
  P.getCurrentTexture = function () { const o = own.get(this), w = this.canvas.width, h = this.canvas.height; if (o.t?.width !== w || o.t?.height !== h) o.t = o.d.device.createTexture({ size: [w, h], format: o.d.format, usage: (o.d.usage ?? 16) | 16, viewFormats: o.d.viewFormats ?? [] }); return o.t; };
}
export const fence = (d, g) => { dev = d; gl = g; return asil(d, g); };
const gc = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (...a) { window.TUVAL = this; return gc.apply(this, a); };
const ch = new MessageChannel(), qu = []; ch.port1.onmessage = () => qu.shift()?.(); export const tick = () => new Promise(r => { qu.push(r); ch.port2.postMessage(0); });
export const med = a => [...a].sort((x, y) => x - y)[a.length >> 1];
// Kare başına ortalama ms.
export async function stream(draw, done, K, ms) {
  const fly = [], t0 = performance.now(); let c = 0, k = 0;
  while (performance.now() - t0 < ms || c < 12) { draw(k++ / 60); c++; fly.push(done()); if (fly.length >= K) await fly.shift(); await tick(); }
  await Promise.all(fly); return (performance.now() - t0) / c;
}
export async function bulk(draw, done, ms, M = 100) { const t0 = performance.now(); let c = 0, k = 0; while (performance.now() - t0 < ms) { for (let i = 0; i < M; i++) { draw(k++ / 60); if (i % 4 == 3) await tick(); } c += M; await done(); } return (performance.now() - t0) / c; }
export async function gpuTime(draw, done, N = 260) {
  const out = [], sum = [];
  if (dev && ts) {
    const res = dev.createBuffer({ size: 1024, usage: GPUBufferUsage.QUERY_RESOLVE | GPUBufferUsage.COPY_SRC });
    const one = async i => { ts.on = true; ts.n = 0; draw(i / 60); ts.on = false; const n = ts.n; if (!n) return; const e = dev.createCommandEncoder(), map = dev.createBuffer({ size: 1024, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST }); e.resolveQuerySet(ts.set, 0, n, res, 0); e.copyBufferToBuffer(res, 0, map, 0, n * 8); dev.queue.submit([e.finish()]); await map.mapAsync(1); const a = new BigUint64Array(map.getMappedRange()).slice(0, n); map.destroy(); let lo = a[0], hi = a[0], s = 0; for (let k = 0; k < n; k += 2) { if (a[k] < lo) lo = a[k]; if (a[k + 1] > hi) hi = a[k + 1]; s += Number(a[k + 1] - a[k]); } out.push(Number(hi - lo) / 1e6); sum.push(s / 1e6); };
    let prev = null; for (let i = 0; i < N; i++) { const p = one(i); if (prev) await prev; prev = p; } await prev;
    return { aralik: +med(out).toFixed(3), gecis_toplam: +med(sum).toFixed(3) };
  }
  const x = gl?.getExtension('EXT_disjoint_timer_query_webgl2'); if (!x) return null;
  const fly = []; for (let i = 0; i < N; i++) { const u = gl.createQuery(); gl.beginQuery(x.TIME_ELAPSED_EXT, u); draw(i / 60); gl.endQuery(x.TIME_ELAPSED_EXT); gl.flush(); fly.push(u); if (fly.length >= 2) { const v = fly.shift(); let n = 0; while (!gl.getQueryParameter(v, gl.QUERY_RESULT_AVAILABLE) && n++ < 1e5) await tick(); out.push(gl.getQueryParameter(v, gl.QUERY_RESULT) / 1e6); gl.deleteQuery(v); } }
  return { aralik: +med(out).toFixed(3) };
}
export async function measure(draw, done, t00) {
  for (let i = 0; i < 6; i++) { sayac = []; draw(i / 60); await done(); izler.push(sayac.length > 20 ? sayac.length + ' geçiş' : sayac.join('+')); } sayac = null; const r = x => +x.toFixed(3), Ks = (q.get('ucus') ?? '2').split(',').map(Number), rules = (q.get('kural') ?? 'cit').split(','), T = +(q.get('ms') ?? 700), rounds = +(q.get('tur') ?? 2), out = {};
  const cpu = []; await stream(draw, done, 2, 1000); const timed = t => { const a = performance.now(); draw(t); cpu.push(performance.now() - a); };
  for (let i = 0; i < rounds; i++) {
    const list = []; for (const rule of rules) if (rule === 'toplu') list.push(['toplu', () => bulk(timed, done, T)]); else if (rule === 'cit') for (const K of Ks) list.push([rule + K, () => stream(timed, done, K, T)]);
    if (i & 1) list.reverse(); for (const [n, f] of list) (out[n] ??= []).push(r(await f()));
  }
  if (rules.includes('sunum')) { const c = window.TUVAL; c.style.display = 'block'; document.body.append(c); const raf = () => new Promise(requestAnimationFrame); for (let i = 0; i < rounds; i++) { for (let k = 0; k < 30; k++) { await raf(); draw(k / 60); } const t0 = performance.now(); let n = 0; while (performance.now() - t0 < T || n < 12) { await raf(); draw(n++ / 60); } await done(); (out.sunum ??= []).push(r((performance.now() - t0) / n)); } c.remove(); }
  const g = wantGpu ? await gpuTime(draw, done) : undefined; draw(1); await done();
  return { cpu: r(med(cpu)), kare: out, gpu: g, ilk_kareler_gecis: wantGpu && dev ? izler : undefined, gecisler: ts?.n / 2 || undefined, gpu_hata: window.GPUHATA?.slice(0, 400) };
}
