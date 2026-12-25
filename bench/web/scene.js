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
// cpu: ana iş parçacığının kare başına ortanca süresi. frame: en çok 2 kare uçuştayken ortalama kare süresi (gerçek akış hızı).
export async function measure(draw, done, t00) {
  draw(0); await done(); const first = performance.now() - t00;
  let k = 1; const run = async (ms, min, rec) => { const fly = [], t0 = performance.now(); let c = 0; while (performance.now() - t0 < ms || c < min) { const a = performance.now(); draw(k++ / 60); rec?.push(performance.now() - a); c++; fly.push(done()); if (fly.length >= 2) await fly.shift(); await tick(); } await Promise.all(fly); return (performance.now() - t0) / c; };
  await run(1200, 8); const cpu = [], frame = await run(2500, 12, cpu); cpu.sort((a, b) => a - b);
  draw(1); await done(); const r = x => +x.toFixed(3);
  return { cpu: r(cpu[cpu.length >> 1]), cpu95: r(cpu[Math.floor(cpu.length * .95)]), frame: r(frame), fps: r(1000 / frame), samples: cpu.length, first: r(first) };
}
// Model sahneleri: ışık, kamera ve dönüş iki motorda aynı formülden gelir. side: kameranın gezdiği uzay.
export const MODEL = q => { const name = q.get('model'), k = +(name.match(/\d+$/)?.[0] ?? 0); return k ? { name, side: Math.cbrt(k) * 3, ambient: .4, sun: 2.5 } : { name, side: 0, ambient: 1, sun: 2 }; };
export const modelCam = (t, side) => side ? cameraAt(t, side) : [Math.sin(t * .5) * 3, 1, 11.5];
export const spin = (i, t) => t * (.5 + (i % 7) / 7);
