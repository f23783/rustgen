// Çizim yolu mikro denemesi. Sorgu: ?sahne=muze|ornek &n=50000 &gorunum=1|2|7 &yol=V0,V3.64.7,... &tur=2 &ms=350 [&dogrula] [&sunum: ayrıca tuval sayfadayken rAF ile gerçek sunum süresi] [&ucus=1,2,3,4,8: ek uçuş taraması] [&sabit: dünya matrisleri yalnız ilk karede yüklenir] [&geo=G: ornek sahnesinde G farklı küre] [&karisik: küme listesi geometriye göre değil düğüm sırasında]
// Yollar: V0 (bundle, 2000 dolaylı, compute ayıklama) + ekler: t = bütün ayıklamalar tek compute geçişinde, a = ayıklama yok (sabit dolaylı), b = her şey ayıklanır (boş çizim), d = ayıklama var, çizim yok
//   V1 (bundle, doğrudan, ayıklama yok) + a = çizim başına setVertexBuffer de var; C1 = CPU ayıklar, bundle'sız doğrudan çizim (yalnız görünenler)
//   V2.T.K tek drawIndirect, V3.T.K iki aşamalı compute + tek drawIndexedIndirect; ek t = bütün compute işi başta, görünüm başına ayrı dilim; V3s.T.K tek aşamalı compute, V3w: ikinci aşama dolaylı değil, en kötü sayıyla dağıtılır; V6.T.K sabit indeks, ayıklama ve compute yok
//   Sona :p eklenirse kırpma 1x1 (piksel işi yok). Hepsi kendi dokusuna çizer (tuval takası yok).
import * as S from './scene.js'; import * as Q from './scene-ucus.js'; import * as G from './shader.js';
const q = new URLSearchParams(location.search), sahne = q.get('sahne') ?? 'muze', view7 = +(q.get('gorunum') ?? 1), dogrula = q.has('dogrula'), sabit = q.has('sabit'), U = GPUBufferUsage;
const ad = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' }), dev = await ad.requestDevice({ requiredLimits: { maxBufferSize: ad.limits.maxBufferSize, maxStorageBufferBindingSize: ad.limits.maxStorageBufferBindingSize } });
dev.addEventListener('uncapturederror', e => { window.ERR ??= e.error.message; }); const done = Q.fence(dev);
const buf = (data, usage) => { const b = dev.createBuffer({ size: Math.max(16, (typeof data === 'number' ? data : data.byteLength) + 3 & ~3), usage: usage | U.COPY_DST | U.COPY_SRC }); if (typeof data !== 'number') dev.queue.writeBuffer(b, 0, data); return b; };
// ---- sahne: geos[{p,n,uv,t,i}], düğüm: geometri, malzeme, konum
const geos = [], nodes = []; let side, tex = null;
if (sahne === 'muze') {
  const name = q.get('model') ?? 'muze-2000', b = await (await fetch(`/${name}.glb`)).arrayBuffer(), dv = new DataView(b), jl = dv.getUint32(12, true), j = JSON.parse(new TextDecoder().decode(new Uint8Array(b, 20, jl))), o = 28 + jl;
  const acc = i => { const a = j.accessors[i], v = j.bufferViews[a.bufferView], c = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 }[a.type]; return new (a.componentType === 5125 ? Uint32Array : Float32Array)(b, o + v.byteOffset, a.count * c); };
  for (const n of j.nodes) { const p = j.meshes[n.mesh].primitives[0], a = p.attributes; nodes.push([geos.length, p.material, n.translation, 0]); geos.push({ p: acc(a.POSITION), n: acc(a.NORMAL), uv: acc(a.TEXCOORD_0), t: a.TANGENT === undefined ? null : acc(a.TANGENT), i: acc(p.indices) }); }
  side = Math.cbrt(nodes.length) * 3; tex = await Promise.all([m => m.pbrMetallicRoughness.baseColorTexture, m => m.pbrMetallicRoughness.metallicRoughnessTexture, m => m.normalTexture].map(async f => { const t = dev.createTexture({ size: [512, 512, 8], format: 'rgba8unorm', mipLevelCount: 10, usage: 22 }); await Promise.all(j.materials.map(async (m, k) => { const im = j.images[j.textures[f(m).index].source], v = j.bufferViews[im.bufferView], bl = new Blob([new Uint8Array(b, o + v.byteOffset, v.byteLength)], { type: im.mimeType }); for (let l = 0; l < 10; l++) { const z = 512 >> l, bm = await createImageBitmap(bl, { resizeWidth: z, resizeHeight: z, resizeQuality: 'medium' }); dev.queue.copyExternalImageToTexture({ source: bm }, { texture: t, mipLevel: l, origin: [0, 0, k] }, [z, z]); } })); return t; }));
} else {
  const T = await import('/node_modules/three/build/three.module.js'), n = +(q.get('n') ?? 50000), s = S.objects(n), d = s.data; side = s.side;
  // &geo=G: örnek eşiği taraması. G farklı geometri (küre, aynı üçgen sayısı), n düğüm.
  const k = +(q.get('geo') ?? 0), src = k ? Array.from({ length: k }, (_, i) => new T.SphereGeometry(.5 + .2 * i / k, 16, 12)) : [new T.BoxGeometry(1, 1, 1), new T.SphereGeometry(.6, 16, 12), new T.ConeGeometry(.6, 1.2, 16), new T.TorusGeometry(.5, .2, 8, 16)];
  for (const g of src) geos.push({ p: g.attributes.position.array, n: g.attributes.normal.array, uv: g.attributes.uv.array, t: null, i: Uint32Array.from(g.index.array) });
  for (let i = 0; i < n; i++) nodes.push([k ? i % k : d[i * 8 + 6], d[i * 8 + 7], [d[i * 8], d[i * 8 + 1], d[i * 8 + 2]], d[i * 8 + 3]]);
}
const N = nodes.length, NG = geos.length; let nv = 0, ni = 0; for (const g of geos) { g.v0 = nv; g.i0 = ni; nv += g.p.length / 3; ni += g.i.length; }
const fill = (get, map) => { const vb = new Float32Array(map.n * 8), ex = new Float32Array(map.n * 10); let o = 0; for (const [g, v] of map) { vb.set([g.p[v*3], g.p[v*3+1], g.p[v*3+2], g.n[v*3], g.n[v*3+1], g.n[v*3+2], g.uv[v*2], g.uv[v*2+1]], o * 8); if (g.t) ex.set([g.t[v*4], g.t[v*4+1], g.t[v*4+2], g.t[v*4+3]], o * 10); ex.set([1, 1, 1, 1, 0, 0], o * 10 + 4); o++; } return [vb, ex]; };
const all = { n: nv, *[Symbol.iterator]() { for (const g of geos) for (let v = 0; v < g.p.length / 3; v++) yield [g, v]; } }, [vb0, ex0] = fill(0, all), idx0 = new Uint32Array(ni); for (const g of geos) idx0.set(g.i, g.i0);
const B = { vb: buf(vb0, U.VERTEX | U.STORAGE), ex: buf(ex0, U.VERTEX | U.STORAGE), ix: buf(idx0, U.INDEX) };
const sph = new Float32Array(NG * 4); geos.forEach((g, k) => { let r = 0; for (let i = 0; i < g.p.length; i += 3) r = Math.max(r, Math.hypot(g.p[i], g.p[i + 1], g.p[i + 2])); sph.set([0, 0, 0, r], k * 4); });
const mesh = new Uint32Array(N * 2), nb = new Uint32Array(N), base = new Uint32Array(NG), cnt = new Uint32Array(NG); nodes.forEach(([g, m], i) => { mesh.set([g, m], i * 2); nb[i] = g; cnt[g]++; }); for (let g = 1; g < NG; g++) base[g] = base[g - 1] + cnt[g - 1];
const ident = new Uint32Array(N), at = [...base]; nodes.forEach(([g], i) => ident[at[g]++] = i);
Object.assign(B, { sph: buf(sph, U.STORAGE), mesh: buf(mesh, U.STORAGE), nb: buf(nb, U.STORAGE), base: buf(base, U.STORAGE), ident: buf(ident, U.VERTEX), worlds: buf(N * 48, U.STORAGE) });
const FR = 16, anim = Array.from({ length: FR }, (_, f) => { const a = new Float32Array(N * 12); nodes.forEach(([, , p, r], i) => { const h = r + f / 60 * (.5 + i % 7 / 7), c = Math.cos(h), s = Math.sin(h); a.set([c, 0, s, p[0], 0, 1, 0, p[1], -s, 0, c, p[2]], i * 12); }); return a; });
// ---- görünümler
const mul = (a, b) => { const r = new Float32Array(16); for (let c = 0; c < 4; c++) for (let i = 0; i < 4; i++) { let s = 0; for (let k = 0; k < 4; k++) s += a[k * 4 + i] * b[c * 4 + k]; r[c * 4 + i] = s; } return r; };
const norm = v => { const l = Math.hypot(...v); return v.map(x => x / l); }, cross = (a, b) => [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]], dot = (a, b) => a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const look = (e, d, up) => { const z = norm(d.map(x => -x)), x = norm(cross(up, z)), y = cross(z, x); return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, e), -dot(y, e), -dot(z, e), 1]); };
const persp = (fov, asp, n, f) => { const t = 1 / Math.tan(fov / 2); return new Float32Array([t / asp, 0, 0, 0, 0, t, 0, 0, 0, 0, f / (n - f), -1, 0, 0, n * f / (n - f), 0]); }, ortho = (r, n, f) => new Float32Array([1 / r, 0, 0, 0, 0, 1 / r, 0, 0, 0, 0, 1 / (n - f), 0, 0, 0, n / (n - f), 1]);
const planes = m => { const r = i => [m[i], m[4 + i], m[8 + i], m[12 + i]], [x, y, z, w] = [0, 1, 2, 3].map(r), out = []; for (const p of [w.map((a, i) => a + x[i]), w.map((a, i) => a - x[i]), w.map((a, i) => a + y[i]), w.map((a, i) => a - y[i]), z, w.map((a, i) => a - z[i])]) { const l = Math.hypot(p[0], p[1], p[2]); out.push(...p.map(v => v / l)); } return out; };
const reach = side * .87, faces = [[[1,0,0],[0,1,0]],[[-1,0,0],[0,1,0]],[[0,1,0],[0,0,1]],[[0,-1,0],[0,0,-1]],[[0,0,1],[0,1,0]],[[0,0,-1],[0,1,0]]], sunD = norm([3, 5, 2]);
const VS = view7 === 7 ? 1024 : 2048, fb = dev.createBuffer({ size: 256 * 7, usage: U.UNIFORM | U.COPY_DST }), fd = new ArrayBuffer(256 * 7), ff = new Float32Array(fd), fu = new Uint32Array(fd); let planeOf = [];
function frame(k, bos, items) {
  if (!sabit || k === 0 || dogrula) dev.queue.writeBuffer(B.worlds, 0, anim[k % FR]); const e = S.cameraAt(k / 60, side), V = [[persp(Math.PI / 3, S.W / S.H, .1, side * 3), look(e, e.map(x => -x), [0, 1, 0])]];
  if (view7 === 2) V.push([ortho(reach, reach, 3 * reach), look(sunD.map(x => x * 2 * reach), sunD.map(x => -x), [0, 1, 0])]); if (view7 === 7) for (const [d, u] of faces) V.push([persp(Math.PI / 2, 1, .1, reach), look([0, 0, 0], d, u)]);
  V.forEach(([p, v], i) => { const o = i * 64, vp = mul(p, v); ff.set(vp, o); ff.set(v, o + 16); ff.set(planeOf[i] = planes(vp), o + 32); fu.set([N, bos, items, 0], o + 56); }); dev.queue.writeBuffer(fb, 0, fd);
}
// ---- hedefler ve boru hatları
const CF = 'rgba8unorm', SF = dogrula ? 'depth32float' : 'depth24plus', color = dev.createTexture({ size: [S.W, S.H], format: CF, usage: 17 }), depth = dev.createTexture({ size: [S.W, S.H], format: 'depth32float', usage: 16 }).createView(), sm = Array.from({ length: view7 - 1 }, () => dev.createTexture({ size: [VS, VS], format: SF, usage: 17 }));
tex ??= [0, 1, 2].map(() => dev.createTexture({ size: [1, 1, 1], format: 'rgba8unorm', usage: 4 })); const mats = new Float32Array(32); for (let i = 0; i < 8; i++) mats.set(sahne === 'muze' ? [1, 1, 1, 1] : [((S.COLORS[i] >> 16) / 255) ** 2.2, ((S.COLORS[i] >> 8 & 255) / 255) ** 2.2, ((S.COLORS[i] & 255) / 255) ** 2.2, S.ROUGH[i]], i * 4); const mb = buf(mats, U.STORAGE);
const VL = [{ arrayStride: 32, attributes: [[0, 0, 'float32x3'], [1, 12, 'float32x3'], [2, 24, 'float32x2']] }, { arrayStride: 4, stepMode: 'instance', attributes: [[3, 0, 'uint32']] }, { arrayStride: 40, attributes: [[4, 0, 'float32x4'], [5, 16, 'float32x4'], [6, 32, 'float32x2']] }].map(l => ({ ...l, attributes: l.attributes.map(([shaderLocation, offset, format]) => ({ shaderLocation, offset, format })) }));
const mod = c => dev.createShaderModule({ code: c }), pipes = new Map(), memo = (k, f) => pipes.get(k) ?? pipes.set(k, f()).get(k);
const constants = { doku: sahne === 'muze' ? 1 : 0 }, prim = { topology: 'triangle-list', cullMode: 'back' };
const draws = (key, code, pull) => memo(key, () => { const m = mod(code); return [dev.createRenderPipeline({ layout: 'auto', vertex: { module: m, entryPoint: 'ana', buffers: pull ? [] : VL }, fragment: { module: m, entryPoint: 'piksel', constants, targets: [{ format: CF }] }, primitive: prim, depthStencil: { format: 'depth32float', depthCompare: 'less', depthWriteEnabled: true } }), dev.createRenderPipeline({ layout: 'auto', vertex: { module: m, entryPoint: 'golge', buffers: pull ? [] : [{ ...VL[0], attributes: [VL[0].attributes[0]] }, VL[1]] }, primitive: prim, depthStencil: { format: SF, depthCompare: 'less', depthWriteEnabled: true } })]; });
const comp = (key, code) => memo(key, () => dev.createComputePipeline({ layout: 'auto', compute: { module: mod(code) } }));
const bg = (p, list, g = 0) => dev.createBindGroup({ layout: p.getBindGroupLayout(g), entries: list.map(([binding, r]) => ({ binding, resource: r instanceof GPUBuffer ? { buffer: r } : r })) }), fr = v => ({ buffer: fb, offset: v * 256, size: 240 });
const texBg = p => bg(p, [...tex.map((t, i) => [i, t.createView({ dimension: '2d-array' })]), [3, dev.createSampler({ magFilter: 'linear', minFilter: 'linear', mipmapFilter: 'linear', addressModeU: 'repeat', addressModeV: 'repeat' })], [4, mb]], 1);
const RP = v => v ? { colorAttachments: [], depthStencilAttachment: { view: sm[v - 1].createView(), depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'store' } } : { colorAttachments: [{ view: color.createView(), loadOp: 'clear', storeOp: 'store', clearValue: [.0627, .0784, .0941, 1] }], depthStencilAttachment: { view: depth, depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'discard' } }, rps = Array.from({ length: view7 }, (_, v) => RP(v));
const own0 = rps[0].colorAttachments[0]?.view; let ctx = null; if (q.has('sunum')) { const c = document.createElement('canvas'); c.width = S.W; c.height = S.H; ctx = c.getContext('webgpu'); ctx.configure({ device: dev, format: CF }); }
const raf = () => new Promise(requestAnimationFrame), sun = async (draw, T) => { document.body.append(ctx.canvas); const at = t => { rps[0].colorAttachments[0].view = ctx.getCurrentTexture().createView(); draw(t); }; for (let k = 0; k < 30; k++) { await raf(); at(k / 60); } const t0 = performance.now(); let n = 0; while (performance.now() - t0 < T || n < 12) { await raf(); at(n++ / 60); } await done(); const r = (performance.now() - t0) / n; ctx.canvas.remove(); rps[0].colorAttachments[0].view = own0; return r; };
const bundle = (v, f) => { const e = dev.createRenderBundleEncoder({ colorFormats: v ? [] : [CF], depthStencilFormat: v ? SF : 'depth32float' }); f(e, v ? 1 : 0); return e.finish(); };
// ---- kümeler: indeks sırasıyla açgözlü bölme, köşeler küme içinde bitişik kopyalanır
const clusters = (T, K) => memo(`c${T}.${K}`, () => {
  const M = 1 << K, vmap = [], tris = [], cl = geos.map(() => []); geos.forEach((g, gi) => { let loc = new Map(), c = null; for (let t = 0; t < g.i.length; t += 3) { const v = [g.i[t], g.i[t + 1], g.i[t + 2]]; if (v[0] === v[1] || v[1] === v[2] || v[0] === v[2]) continue; const add = new Set(v.filter(x => !loc.has(x))).size; if (!c || c.count === T || loc.size + add > M) { c = { vbase: vmap.length, tri: tris.length, count: 0 }; cl[gi].push(c); loc = new Map(); } const l = v.map(x => loc.get(x) ?? (loc.set(x, loc.size), vmap.push([g, x]), loc.size - 1)); tris.push(l[0] | l[1] << 8 | l[2] << 16); c.count++; } });
  vmap.n = vmap.length; const [vb, ex] = fill(0, vmap); let ne = 0, nt = 0; for (const [g] of nodes) { ne += cl[g].length; for (const c of cl[g]) nt += c.count; } const items = new Uint32Array(ne * 4); let k = 0; const sira = q.has('karisik') ? nodes.keys() : ident; for (const i of sira) { const g = nodes[i][0]; for (const c of cl[g]) items.set([i, c.vbase, c.tri, c.count], 4 * k++); }
  return { ne, nt, tpc: nt / ne, vdup: vmap.length / nv, items: buf(items, U.STORAGE), rawItems: items, rawTris: tris, tris: buf(new Uint32Array(tris), U.STORAGE), vb: buf(vb, U.STORAGE), ex: buf(ex, U.STORAGE) };
});
const WX = 256, al = x => Math.ceil(x / 256) * 256;
function build(name) {
  const [main, ...o] = name.split(':'), [yol, T = 64, K = 7] = main.split('.'), t = +T, k = +K, kind = yol.slice(0, 2), x = yol.slice(2), clip = o.includes('p'), sc = p => { if (clip) p.setScissorRect(0, 0, 1, 1); };
  const views = [...Array(view7).keys()], own = []; const mk = (s, u) => { const b = buf(s, u); own.push(b); return b; }; let enc, info = {};
  if (kind === 'V0' || kind === 'V1' || kind === 'C1') {
    const P = draws('V0', G.CIZ), args = new Uint32Array(NG * 5); geos.forEach((g, i) => args.set([g.i.length, x.includes('a') ? cnt[i] : 0, g.i0, g.v0, 0], i * 5)); const reset = mk(args, 0), sl = al(NG * 20), vl = al(N * 4), ind = mk(sl * view7, U.INDIRECT | U.STORAGE), vis = mk(vl * view7, U.VERTEX | U.STORAGE), cull = comp('cull', G.CULL);
    const cb = views.map(v => bg(cull, [[0, fr(v)], [1, B.worlds], [2, B.mesh], [3, B.sph], [4, B.nb], [5, B.base], [6, { buffer: ind, offset: v * sl, size: NG * 20 }], [7, { buffer: vis, offset: v * vl, size: N * 4 }]]));
    if (x.includes('a')) { const e = dev.createCommandEncoder(); for (const v of views) { e.copyBufferToBuffer(reset, 0, ind, v * sl, NG * 20); e.copyBufferToBuffer(B.ident, 0, vis, v * vl, N * 4); } dev.queue.submit([e.finish()]); }
    const gb = views.map(v => bg(P[v ? 1 : 0], v ? [[0, fr(v)], [1, B.worlds]] : [[0, fr(v)], [1, B.worlds], [2, B.mesh]])), tb = texBg(P[0]);
    const setup = (e, v) => { e.setPipeline(P[v ? 1 : 0]); e.setBindGroup(0, gb[v]); if (!v) { e.setBindGroup(1, tb); e.setVertexBuffer(2, B.ex); } e.setVertexBuffer(0, B.vb); e.setIndexBuffer(B.ix, 'uint32'); };
    const bun = kind === 'C1' ? null : views.map(v => bundle(v, e => { setup(e, v); if (kind === 'V1') { e.setVertexBuffer(1, B.ident); geos.forEach((g, i) => { if (x.includes('a')) { e.setVertexBuffer(1, B.ident, base[i] * 4); e.drawIndexed(g.i.length, cnt[i], g.i0, g.v0, 0); } else e.drawIndexed(g.i.length, cnt[i], g.i0, g.v0, base[i]); }); } else geos.forEach((g, i) => { e.setVertexBuffer(1, vis, v * vl + base[i] * 4); e.drawIndexedIndirect(ind, v * sl + i * 20); }); }));
    const doCull = kind === 'V0' && !x.includes('a'), reset1 = (e, v) => e.copyBufferToBuffer(reset, 0, ind, v * sl, NG * 20), cu = (p, v) => { p.setPipeline(cull); p.setBindGroup(0, cb[v]); p.dispatchWorkgroups(Math.ceil(N / 64)); }; info.cizim = NG;
    enc = (e, f) => {
      frame(f, x.includes('b') ? 1 : 0, 0); if (doCull && x.includes('t')) { for (const v of views) reset1(e, v); const p = e.beginComputePass(); for (const v of views) cu(p, v); p.end(); }
      for (const v of [...views].reverse()) {
        if (doCull && !x.includes('t')) { reset1(e, v); const p = e.beginComputePass(); cu(p, v); p.end(); }
        const p = e.beginRenderPass(rps[v]); sc(p);
        if (kind === 'C1') { setup(p, v); p.setVertexBuffer(1, B.ident); const L = planeOf[v]; nodes: for (let i = 0; i < N; i++) { const g = nodes[i][0], c = nodes[i][2], r = sph[g * 4 + 3]; for (let j = 0; j < 24; j += 4) if (L[j] * c[0] + L[j + 1] * c[1] + L[j + 2] * c[2] + L[j + 3] < -r) continue nodes; p.drawIndexed(geos[g].i.length, 1, geos[g].i0, geos[g].v0, base[g]); } }
        else if (!x.includes('d')) p.executeBundles([bun[v]]); p.end();
      }
    };
  } else {
    const c = clusters(t, k), slices = x.includes('t') ? view7 : 1; info = { kume: c.ne, ucgen_kume: +c.tpc.toFixed(1), kose_kopya: +c.vdup.toFixed(2) };
    if (kind === 'V6') {
      const P = draws('V3.' + k, G.CIZ_V3(k), 1), ids = new Uint32Array(c.nt * 3), vt = new Uint32Array(c.ne * 2); let w = 0; for (let i = 0; i < c.ne; i++) { const [n, vb, tr, m] = c.rawItems.subarray(i * 4, i * 4 + 4); vt.set([n, vb], i * 2); for (let j = 0; j < m; j++) { const q = c.rawTris[tr + j]; ids[w++] = (i << k | q & 255) >>> 0; ids[w++] = (i << k | q >> 8 & 255) >>> 0; ids[w++] = (i << k | q >> 16 & 255) >>> 0; } }
      const ib = mk(ids, U.INDEX), vi = mk(vt, U.STORAGE), gb = views.map(v => bg(P[v ? 1 : 0], v ? [[0, fr(v)], [1, B.worlds], [3, vi], [4, c.vb]] : [[0, fr(v)], [1, B.worlds], [2, B.mesh], [3, vi], [4, c.vb], [5, c.ex]])), tb = texBg(P[0]);
      enc = (e, f) => { frame(f, 0, c.ne); for (const v of [...views].reverse()) { const p = e.beginRenderPass(rps[v]); sc(p); p.setPipeline(P[v ? 1 : 0]); p.setBindGroup(0, gb[v]); if (!v) p.setBindGroup(1, tb); p.setIndexBuffer(ib, 'uint32'); p.drawIndexed(ids.length); p.end(); } };
    } else {
      const v3 = kind === 'V3', single = x.includes('s'), P = v3 ? draws('V3.' + k, G.CIZ_V3(k), 1) : draws('V2', G.CIZ_V2, 1), Sv = al(c.ne * 8), Sw = al(c.ne * 16), Si = al(c.nt * 12), reset = mk(new Uint32Array([0, 1, 0, 0, 0, t * 3, 0, 0, 0, WX, 0, 1]), 0), args = mk(256 * slices, U.INDIRECT | U.STORAGE), vis = mk(Sv * slices, U.STORAGE), work = mk(Sw * slices, U.STORAGE), ib = v3 ? mk(Si * slices, U.STORAGE | U.INDEX) : null; info.indeks_MB = v3 ? +(Si * slices / 1e6).toFixed(1) : 0;
      const sl = (b, z, v, s) => ({ buffer: b, offset: z * (slices > 1 ? v : 0), size: s }), aA = v => sl(args, 256, v, 48), aV = v => sl(vis, Sv, v, c.ne * 8), aW = v => sl(work, Sw, v, c.ne * 16), aI = v => sl(ib, Si, v, c.nt * 12);
      const A = single ? comp(`tek${t}.${k}`, G.KUME_TEK(t, k)) : comp(`a${t}`, G.KUME_A(t, WX)), Bp = v3 && !single ? comp(`b${t}.${k}`, G.KUME_B(t, k, WX)) : null;
      const ba = views.map(v => bg(A, single ? [[0, fr(v)], [1, B.worlds], [2, B.mesh], [3, B.sph], [4, c.items], [5, aV(v)], [6, c.tris], [7, aA(v)], [8, aI(v)]] : [[0, fr(v)], [1, B.worlds], [2, B.mesh], [3, B.sph], [4, c.items], [5, aV(v)], [6, aW(v)], [7, aA(v)]])), bb = Bp && views.map(v => bg(Bp, [[0, aW(v)], [1, c.tris], [2, aA(v)], [3, aI(v)]]));
      const gb = views.map(v => bg(P[v ? 1 : 0], [[0, fr(v)], [1, B.worlds], ...(v ? [] : [[2, B.mesh]]), [3, aV(v)], [4, c.vb], ...(v ? [] : [[5, c.ex]]), ...(v3 ? [] : [[6, aW(v)], [7, c.tris]])])), tb = texBg(P[0]);
      const g = single ? c.ne : Math.ceil(c.ne / 64), gy = Math.ceil(g / 65535), gx = Math.ceil(g / gy), off = v => slices > 1 ? v * 256 : 0;
      const pa = (p, v) => { p.setPipeline(A); p.setBindGroup(0, ba[v]); p.dispatchWorkgroups(gx, gy); }, pb = (p, v) => { if (Bp) { p.setPipeline(Bp); p.setBindGroup(0, bb[v]); if (x.includes('w')) p.dispatchWorkgroups(WX, Math.ceil(c.ne / WX)); else p.dispatchWorkgroupsIndirect(args, off(v) + 36); } };
      const draw = (p, v) => { sc(p); p.setPipeline(P[v ? 1 : 0]); p.setBindGroup(0, gb[v]); if (!v) p.setBindGroup(1, tb); if (v3) { p.setIndexBuffer(ib, 'uint32', slices > 1 ? v * Si : 0, c.nt * 12); p.drawIndexedIndirect(args, off(v)); } else p.drawIndirect(args, off(v) + 20); };
      enc = (e, f) => {
        frame(f, x.includes('b') ? 1 : 0, c.ne); if (slices > 1 || x.includes('t')) { for (const v of views) e.copyBufferToBuffer(reset, 0, args, off(v), 48); const p = e.beginComputePass(); for (const v of views) pa(p, v); for (const v of views) pb(p, v); p.end(); }
        for (const v of [...views].reverse()) { if (!x.includes('t')) { e.copyBufferToBuffer(reset, 0, args, 0, 48); const p = e.beginComputePass(); pa(p, v); pb(p, v); p.end(); } const p = e.beginRenderPass(rps[v]); draw(p, v); p.end(); }
      }; info.args = args;
    }
  }
  return { info, own, draw: tt => { const e = dev.createCommandEncoder(); enc(e, Math.round(tt * 60)); dev.queue.submit([e.finish()]); } };
}
// ---- doğrulama: renk ve bütün gölge haritaları V0 ile piksel piksel
async function read(tx, bpp) { const w = tx.width, h = tx.height, row = al(w * bpp), b = dev.createBuffer({ size: row * h, usage: U.MAP_READ | U.COPY_DST }), e = dev.createCommandEncoder(); e.copyTextureToBuffer({ texture: tx }, { buffer: b, bytesPerRow: row }, [w, h]); dev.queue.submit([e.finish()]); await b.mapAsync(1); const s = new Uint8Array(b.getMappedRange()), o = new Uint8Array(w * h * bpp); for (let y = 0; y < h; y++) o.set(s.subarray(y * row, y * row + w * bpp), y * w * bpp); b.destroy(); return o; }
const names = (q.get('yol') ?? 'V0').split(','), out = {}, r3 = v => +v.toFixed(3);
try {
  const paths = names.map(n => { const p = build(n); out[n] = { ...p.info, cit2: [], cit8: [], cpu: [], gpu: [], gecis: [] }; delete out[n].args; return p; }); await done(); if (window.ERR) throw Error(window.ERR);
  if (dogrula) {
    let ref; for (let i = 0; i < paths.length; i++) {
      paths[i].draw(.2); const c = await read(color, 4), d = []; for (const t of sm) d.push(new Float32Array((await read(t, 4)).buffer)); const lit = c.reduce((a, v, j) => a + (j % 4 == 1 && v !== 20), 0);
      if (!ref) ref = { c, d }; let bad = 0, mx = 0; for (let j = 0; j < c.length; j++) { const f = Math.abs(c[j] - ref.c[j]); if (f > mx) mx = f; if (f > 2) bad++; } let db = 0, dn = 0, dolu = 0; d.forEach((a, v) => a.forEach((z, j) => { dn++; if (z < 1) dolu++; if (Math.abs(z - ref.d[v][j]) > 1e-5) db++; }));
      out[names[i]] = { ...paths[i].info, args: undefined, dolu_piksel: lit, renk_fark_2den_buyuk: bad, en_buyuk_fark: mx, golge_farkli: db, golge_dolu: dolu, golge_piksel: dn };
      const cv = document.createElement('canvas'); cv.width = S.W; cv.height = S.H; cv.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(c.buffer), S.W, S.H), 0, 0); document.body.append(cv); cv.title = names[i];
    }
  } else {
    const T = +(q.get('ms') ?? 300); await Q.stream(paths[0].draw, done, 2, 1200);
    for (let r = 0; r < +(q.get('tur') ?? 2); r++) { const o = names.map((_, i) => i); if (r & 1) o.reverse(); for (const i of o) { const R = out[names[i]], cpu = [], d = t => { const a = performance.now(); paths[i].draw(t); cpu.push(performance.now() - a); }; await Q.stream(d, done, 2, 120); R.cit2.push(r3(await Q.stream(d, done, 2, T))); R.cit8.push(r3(await Q.stream(d, done, 8, T))); R.cpu.push(r3(Q.med(cpu))); if (ctx) (R.sunum ??= []).push(r3(await sun(d, T * 2))); if (q.has('ucus')) for (const K of q.get('ucus').split(',')) ((R.K ??= {})[K] ??= []).push(r3(await Q.stream(d, done, +K, T))); const g = await Q.gpuTime(paths[i].draw, done, 80); if (g) { R.gpu.push(g.aralik); R.gecis.push(g.gecis_toplam); } } }
  }
  if (window.ERR) throw Error(window.ERR); window.RESULT = { sahne, gorunum: view7, dugum: N, geometri: NG, ucgen: ni / 3, kose: nv, yollar: out };
} catch (e) { window.RESULT = { error: String(e.stack || e), ERR: window.ERR, yollar: out }; }
