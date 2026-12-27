// Bağımsız incelemenin (v0.7) bulguları; her test bulgunun en küçük tetikleyicisidir.
import test from 'node:test'; import assert from 'node:assert/strict';
import * as T from '../index.js'; import { Bridge } from '../src/bridge.js'; import { NativeRenderer } from '../src/native.js';
globalThis.ProgressEvent ??= class extends Event {};   // three.js FileLoader ister, Node'da yok
const start = () => { const s = new T.Scene(), b = new Bridge(s); return { s, b, sync: () => b.sync(true) }; };
const mesh = m => new T.Mesh(new T.BoxGeometry(), m ?? new T.MeshStandardMaterial()), x = (b, n) => b.native.world(n._id)[9], data = (w = 2, h = 1) => { const t = new T.DataTexture(new Uint8Array(w * h * 4), w, h); t.needsUpdate = true; return t; };
const textures = b => b.native.counts()[3];
/** Son yüklenen doku pikselleri. */
const spy = b => { const out = [], real = b.native.set_texture; b.native.set_texture = function (...a) { out.push(a[3].slice()); return real.apply(this, a); }; return out; };

test('1-2: bozuk dizi uzunluğu panik değil hata verir', () => {
  const { s, sync } = start(), g = new T.BoxGeometry(); g.attributes.normal.array = new Float32Array(3); s.add(new T.Mesh(g)); assert.throws(sync, /differ in length/); sync();
  for (const t of [new T.DataTexture(new Uint16Array(4), 2, 2, T.RGBAFormat, T.HalfFloatType), new T.DataTexture(new Uint8Array(1), 2, 2)]) { const e = start(); t.needsUpdate = true; e.s.environment = t; assert.throws(e.sync); e.s.add(mesh()); e.sync(); assert.equal(e.b.count, 1); }
});
test('3: geçersiz geometri atanırken reddedilir', () => { const m = mesh(); assert.throws(() => { m.geometry = null; }, TypeError); assert.throws(() => new T.Mesh({}), TypeError); assert.throws(() => { m.material = new T.Material(); }, TypeError); });
test('4: bozuk doku başka malzemeleri kuyrukta bırakmaz', () => {
  const { s, b, sync } = start(), bad = new T.DataTexture(new Uint8Array(1), 2, 1); bad.needsUpdate = true; const m = new T.MeshStandardMaterial({ roughnessMap: bad, metalness: 1 }), other = mesh(); s.add(mesh(m), other); assert.throws(sync, /RGBA8/); m.roughnessMap = null; other.material.color.set(0); sync(); assert.equal(b.native.counts()[2], 2); assert.equal(b.materials.length, 0); assert.equal(textures(b), 0);
});
test('5, 15: ayrı pürüz ve metal dokusu canlı izlenir', () => {
  const { s, b, sync } = start(), up = spy(b), r = data(), m = new T.MeshStandardMaterial({ roughnessMap: r, metalness: 1 }); s.add(mesh(m)); sync(); assert.deepEqual([...up.at(-1).slice(0, 4)], [255, 0, 255, 255]);
  r.image.data[1] = 123; r.needsUpdate = true; sync(); assert.equal(up.at(-1)[1], 123); const late = new T.Texture(); m.metalnessMap = late; sync(); late.image = { data: new Uint8Array(8).fill(77), width: 2, height: 1 }; late.needsUpdate = true; sync(); assert.deepEqual([...up.at(-1).slice(0, 4)], [255, 123, 77, 255]);
  r.offset.x = .5; sync(); assert.equal(m._merged.texture.matrix.elements[6], .5); const wide = data(4); wide.image.data.fill(9); m.metalnessMap = wide; sync(); assert.equal(up.at(-1)[2], 255); m.metalnessMap = r; sync(); assert.equal(textures(b), 1);
});
test('6, 14: birleşik ve değiştirilen dokular sızmaz', () => {
  const { s, b, sync } = start(); for (let i = 0; i < 5; i++) { const t = data(), n = mesh(new T.MeshStandardMaterial({ roughnessMap: t, metalness: 1 })); s.add(n); sync(); assert.equal(textures(b), 1); t.dispose(); n.material.dispose(); s.remove(n); sync(); assert.equal(textures(b), 0); }
  const t = data(), n = mesh(new T.MeshStandardMaterial({ map: t })); s.add(n); for (let i = 0; i < 5; i++) { t.copy(data()); sync(); assert.equal(textures(b), 1); } t.dispose(); n.material.dispose(); s.remove(n); sync(); assert.equal(textures(b), 0);
});
const triangle = { asset: { version: '2.0' }, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0 }], meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }], buffers: [{ uri: 'a%20b.bin', byteLength: 36 }], bufferViews: [{ buffer: 0, byteLength: 36 }], accessors: [{ bufferView: 0, componentType: 5126, count: 3, type: 'VEC3', min: [0, 0, 0], max: [1, 1, 0] }] }, bin = new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0]);
const load = async (t, uri, base) => { const asked = []; t.mock.method(globalThis, 'fetch', async r => { asked.push(r.url); return new Response(bin.buffer.slice(0)); }); return [await new T.GLTFLoader().parseAsync(JSON.stringify({ ...triangle, buffers: [{ uri, byteLength: 36 }] }), base), asked]; };
test('7: yüklenen geometri düzenlenebilir', async t => {
  const [g] = await load(t, 'x.bin', 'https://a.example/'), n = g.scene.children[0], { s, b, sync } = start(), sent = []; s.add(g.scene); sync(); const real = b.native.set_geometry; b.native.set_geometry = function (...a) { sent.push(a[1][0]); return real.apply(this, a); };
  assert.equal(n.geometry.attributes.position.count, 3); sync(); assert.deepEqual(sent, []); n.geometry.translate(4, 0, 0); sync(); assert.deepEqual(sent, [4]); const [h] = await load(t, 'y.bin', 'https://a.example/'), k = h.scene.children[0].geometry; k.setIndex([2, 1, 0]); assert.deepEqual([...k.index.array], [2, 1, 0]); assert.equal(k.attributes.position.count, 3);
});
test('8, 16: glTF adresleri three.js gibi çözülür', async t => {
  for (const [uri, want] of [['a%20b.bin', 'https://a.example/sub/a%20b.bin'], ['/base.bin', 'https://a.example/base.bin'], ['https://cdn.example/a.bin', 'https://cdn.example/a.bin']]) { const [g, asked] = await load(t, uri, 'https://a.example/sub/'); assert.equal(g.scene.children.length, 1); assert.deepEqual(asked, [want]); t.mock.restoreAll(); }
});
test('9: matrixAutoUpdate = false iken matris esastır', () => {
  const { s, b, sync } = start(), o = new T.Object3D(); s.add(o); o.matrixAutoUpdate = false; o.matrix.makeTranslation(3, 0, 0); o.updateMatrixWorld(true); sync(); assert.equal(x(b, o), 3); assert.equal(o.matrixWorld.elements[12], 3); o.position.x = 9; sync(); assert.equal(x(b, o), 3); o.updateMatrix(); sync(); assert.equal(x(b, o), 9);
  o.applyMatrix4(new T.Matrix4().makeTranslation(1, 0, 0)); sync(); assert.deepEqual([x(b, o), o.position.x], [10, 10]); o.matrixAutoUpdate = true; o.position.x = 2; sync(); assert.equal(x(b, o), 2);
});
test('10: ortak kaynaklar eski sahneleri tutmaz', async () => {
  const g = new T.BoxGeometry(), m = new T.MeshStandardMaterial({ map: data() }), refs = []; (() => { for (let i = 0; i < 10; i++) { const { s, b, sync } = start(); s.add(new T.Mesh(g, m)); sync(); refs.push(new WeakRef(b)); } })();
  const { setFlagsFromString } = await import('node:v8'), { runInNewContext } = await import('node:vm'); setFlagsFromString('--expose_gc'); const gc = runInNewContext('gc'); for (let i = 0; i < 5; i++) { await new Promise(r => setTimeout(r, 5)); gc(); } assert.ok(refs.filter(r => r.deref()).length <= 1);
});
test('11: rotation.order değişimi bayat açıyı kullanmaz', () => { const o = new T.Object3D(); o.quaternion.setFromEuler(new T.Euler(.1, .2, .3)); o.rotation.order = 'YXZ'; const e = new T.Euler(.1, .2, .3, 'YXZ'), q = new T.Quaternion().setFromEuler(e); assert.ok(o.quaternion.angleTo(q) < 1e-7); });
test('12: kopyalanan sahnenin kök dönüşümü uygulanır', () => { const s = new T.Scene(); s.add(new T.Group()); s.position.x = 20; const c = s.clone(), b = new Bridge(c); b.sync(); assert.equal(x(b, c.children[0]), 20); });
test('13: iç içe nitelikte needsUpdate', () => { const { s, b, sync } = start(), g = new T.BufferGeometry(), i = new T.InterleavedBuffer(new Float32Array(18), 6); g.setAttribute('position', new T.InterleavedBufferAttribute(i, 3, 0)); g.setAttribute('normal', new T.InterleavedBufferAttribute(i, 3, 3)); s.add(new T.Mesh(g)); sync(); let n = 0; const real = b.native.set_geometry; b.native.set_geometry = function (...a) { n++; return real.apply(this, a); }; sync(); assert.equal(n, 0); g.attributes.position.setX(0, 5); i.needsUpdate = true; sync(); assert.equal(n, 1); });

/** GPU'suz sahte çizici. */
function fake(t) { const made = []; globalThis.requestAnimationFrame ??= () => 0; globalThis.cancelAnimationFrame ??= () => {}; t.mock.method(NativeRenderer, 'create', () => new Promise(done => made.push(() => { const n = { freed: false, free() { n.freed = true; }, resize() {}, render() {} }; done(n); return n; }))); return made; }
const canvas = () => ({ width: 300, height: 150, style: {} });
test('17: dispose, bekleyen başlatmayı geçersiz kılar', async t => { const made = fake(t), r = new T.WebGPURenderer({ canvas: canvas() }), p = r.init(); r.dispose(); const q = r.init(); const second = made[1](); await q; const first = made[0](); await p.catch(() => {}); assert.equal(r.initialized, true); assert.equal(first.freed, true); assert.equal(second.freed, false); });
test('18: tek animasyon döngüsü kalır', async t => { const made = fake(t); let id = 0; const queue = new Map(); t.mock.method(globalThis, 'requestAnimationFrame', f => { queue.set(++id, f); return id; }); t.mock.method(globalThis, 'cancelAnimationFrame', i => queue.delete(i)); const r = new T.WebGPURenderer({ canvas: canvas() }); let n = 0; const f = () => n++, both = Promise.all([r.setAnimationLoop(f), r.setAnimationLoop(f)]); made[0](); await both; assert.equal(queue.size, 1); const step = [...queue.values()][0]; queue.clear(); step(1); assert.equal(n, 1); r.setAnimationLoop(null); assert.equal(queue.size, 0); });
test('19: katmanlar', () => { const { s, b } = start(), cam = new T.PerspectiveCamera(), a = mesh(), c = mesh(), l = new T.PointLight(); a.add(c); s.add(a, l); const shown = () => { b.sync(true, cam.layers.mask); return b.native.counts()[4]; }; assert.equal(shown(), 2); a.layers.set(1); assert.equal(shown(), 1); cam.layers.enable(1); assert.equal(shown(), 2); cam.layers.set(1); assert.equal(shown(), 1); a.material = new T.MeshBasicMaterial(); assert.equal(shown(), 1); s.add(mesh()); assert.equal(shown(), 1); cam.layers.set(0); assert.equal(shown(), 2); });
test('20: Scene olmayan kök; çizilmiş sahne başka sahneye eklenebilir', () => { const g = new T.Group(), n = mesh(); g.add(n); g.position.x = 2; const b = new Bridge(g); b.sync(); assert.equal(x(b, n), 2); const { s, b: outer, sync } = start(); s.add(g); sync(); assert.equal(x(outer, n), 2); assert.equal(outer.count, 2); s.remove(g); sync(); assert.equal(outer.count, 0); });
test('21: kaldırma olayında geri eklenen nesne tutarlı kalır', () => { const { s, sync } = start(), a = mesh(), c = mesh(); s.add(a, c); sync(); a.addEventListener('removed', () => s.add(c)); s.remove(a, c); assert.equal(s.children.includes(c), c.parent === s); sync(); });
test('22-25: küçük uyumluluk farkları', () => {
  const r = new T.WebGPURenderer({ canvas: canvas() }); r.setSize(0, 0); assert.deepEqual(r.getDrawingBufferSize().toArray(), [1, 1]); const m = new T.MeshBasicMaterial(); m.needsUpdate = true; assert.equal(m.version, 1);
  const o = new T.Object3D(); o.up.set(1, 0, 0); o.layers.set(3); o.userData = { a: 1 }; o.frustumCulled = false; o.copy(new T.Object3D()); assert.deepEqual([o.up.y, o.layers.mask, o.userData, o.frustumCulled], [1, 1, {}, true]); const c = new T.PerspectiveCamera(); c.scale.setScalar(2); assert.equal(c.matrixWorldInverse.elements[0], 1);
});
