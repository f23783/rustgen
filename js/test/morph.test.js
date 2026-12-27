// Morph hedefleri. Hakem: gerçek three.js; aynı işlemler iki tarafa da uygulanır.
import test from 'node:test'; import assert from 'node:assert/strict';
import * as R from '../index.js'; import { Bridge } from '../src/bridge.js';
import * as T from '../../bench/web/node_modules/three/build/three.core.js';

function rng(seed) { let s = seed >>> 0; return () => (s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 2 ** 32; }
const near = (a, b, e, what) => { a = [...a]; b = [...b]; assert.equal(a.length, b.length, what); a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) <= e * (1 + Math.abs(b[i])), `${what}[${i}]: ${v} != ${b[i]}`)); };
/** `count` hedefli küre; hedefler rastgele kaymalar. */
function blob(M, count, seed = 3, relative = true) {
  const r = rng(seed), g = new M.SphereGeometry(1, 8, 6), p = g.attributes.position, n = p.count, list = size => Array.from({ length: count }, (_, k) => { const a = new M.Float32BufferAttribute(Array.from({ length: n * size }, () => r() < .4 ? 0 : r() - .5), size); a.name = 'h' + k; return a; });
  g.morphAttributes.position = list(3); g.morphAttributes.normal = list(3); g.morphTargetsRelative = relative; const m = new M.Mesh(g, new M.MeshStandardMaterial()); m.name = 'yüz'; return m;
}
const wasm = (b, m) => { b.sync(); return [...b.native.weights(m._id)].slice(0, m.morphTargetInfluences.length); };

test('karıştırıcı, rastgele eylem sırasında three.js ile aynı ağırlıkları verir', () => {
  for (let seed = 1; seed <= 12; seed++) {
    const r = rng(seed * 17), N = [1, 3, 4, 5, 9, 52][seed % 6], sides = [R, T].map(M => {
      const q = rng(seed), root = new M.Group(), mesh = blob(M, N), other = blob(M, 2, 9); other.name = 'öteki'; const single = blob(M, 2, 5); single.name = 'tek'; root.add(mesh, other, single); const keys = n => { let t = 0; return Float32Array.from({ length: n }, () => (t += .05 + q() * .3) - .05); }, shared = keys(9);
      const track = (name, n, times, mode) => new M.NumberKeyframeTrack(name + '.morphTargetInfluences', times, Array.from({ length: times.length * n }, () => q() * 1.5 - .25), mode);
      const clips = [[track('yüz', N, shared), track('öteki', 2, shared), new M.VectorKeyframeTrack('yüz.position', shared, Array.from({ length: 27 }, q))], [track('yüz', N, keys(5), M.InterpolateDiscrete)], [track('yüz', N, keys(6), M.InterpolateSmooth), new M.NumberKeyframeTrack('tek.morphTargetInfluences[h1]', [0, 1], [0, 1])]].map((t, i) => new M.AnimationClip('abc'[i], -1, t));
      const mixer = new M.AnimationMixer(root); return { M, root, mesh, other, single, mixer, act: i => mixer.clipAction(clips[i]), clips };
    });
    const scene = new R.Scene(), bridge = new Bridge(scene); scene.add(sides[0].root);
    for (let step = 0; step < 200; step++) {
      const k = Math.floor(r() * 12), i = Math.floor(r() * 3), j = (i + 1) % 3, x = r(), y = r();
      for (const s of sides) { const a = s.act(i), M = s.M;
        [() => a.play(), () => a.stop(), () => a.fadeIn(x), () => a.fadeOut(x), () => a.play().crossFadeFrom(s.act(j), x, y < .5), () => a.setEffectiveWeight(x), () => a.setEffectiveTimeScale(x * 3 - 1), () => a.setLoop([M.LoopOnce, M.LoopRepeat, M.LoopPingPong][Math.floor(x * 3)], y < .5 ? 2 : Infinity), () => a.reset(), () => { a.time = x; }, () => { if (x < .2) s.mixer.stopAllAction(); else if (x < .4) s.mixer.uncacheClip(s.clips[i]); }, () => { s.mesh.morphTargetInfluences[Math.floor(x * N)] = y; }][k](); }
      const dt = r() < .1 ? -r() * .2 : r() * .15; for (const s of sides) s.mixer.update(dt); const what = `tohum ${seed} adım ${step} işlem ${k}`;
      for (const key of ['mesh', 'other', 'single']) near(sides[0][key].morphTargetInfluences, sides[1][key].morphTargetInfluences, 2e-6, `${what} ${key}`);
      near(sides[0].mesh.position.toArray(), sides[1].mesh.position.toArray(), 2e-6, what); if (step % 7 === 0) near(wasm(bridge, sides[0].mesh), sides[1].mesh.morphTargetInfluences, 2e-6, what + ' wasm');
    }
  }
});

test('ek katman ve AnimationUtils three.js ile eş', () => {
  const [a, b] = [R, T].map(M => {
    const m = blob(M, 6), clip = (k, name) => new M.AnimationClip(name, -1, [new M.NumberKeyframeTrack('.morphTargetInfluences', [0, 1], Array.from({ length: 12 }, (_, i) => i * k))]), x = new M.AnimationMixer(m), add = clip(.05, 'ek'); M.AnimationUtils.makeClipAdditive(add);
    x.clipAction(clip(.1, 'ana')).play(); x.clipAction(add).setEffectiveWeight(.5).play(); x.update(.3); return m;
  });
  near(a.morphTargetInfluences, b.morphTargetInfluences, 1e-6, 'ağırlık'); assert.ok(a.morphTargetInfluences[5] > .3);
});

test('mesh: sözlük, kopya, köşe, ışın ve sınır three.js ile eş', () => {
  for (const relative of [true, false]) {
    const [a, b] = [R, T].map(M => { const m = blob(M, 5, 4, relative); [.3, 0, -.4, 1.2, 0].forEach((w, i) => { m.morphTargetInfluences[i] = w; }); m.position.x = 2; m.updateMatrixWorld(); const c = m.clone(); m.morphTargetInfluences[1] = 9; const ray = new M.Raycaster(new M.Vector3(2.1, .1, 5), new M.Vector3(0, 0, -1)); return { m, c, v: Array.from({ length: 40 }, (_, i) => c.getVertexPosition(i, new M.Vector3()).toArray()).flat(), hit: ray.intersectObject(c).map(h => h.distance), box: new M.Box3().setFromBufferAttribute(m.geometry.attributes.position), sphere: (m.geometry.computeBoundingSphere(), m.geometry.boundingSphere) }; });
    assert.deepEqual(a.c.morphTargetDictionary, b.c.morphTargetDictionary); assert.deepEqual(a.c.morphTargetInfluences, b.c.morphTargetInfluences); near(a.v, b.v, 1e-12, 'köşe'); assert.ok(a.hit.length > 0); near(a.hit, b.hit, 1e-9, 'ışın'); assert.equal(a.sphere.radius, b.sphere.radius);
  }
  const m = new R.Mesh(new R.BoxGeometry(), new R.MeshBasicMaterial()); assert.equal(m.morphTargetInfluences, undefined); m.geometry = blob(R, 2).geometry; assert.equal(m.morphTargetInfluences, undefined); m.updateMorphTargets(); assert.deepEqual(m.morphTargetInfluences, [0, 0]);
});

test('ağırlıklar wasm\'a yalnız değişince gider; dizi değişimi, sahne değişimi ve silme', () => {
  const s = new R.Scene(), other = new R.Scene(), b = new Bridge(s), c = new Bridge(other), m = blob(R, 6), still = blob(R, 3), sent = []; s.add(m, still); still.morphTargetInfluences[2] = 1; const set = b.native.set_weights.bind(b.native); b.native.set_weights = n => { sent.push(n); set(n); };
  assert.deepEqual(wasm(b, still), [0, 0, 1]); assert.deepEqual(sent, [8 + 5]); b.sync(); b.sync(); assert.equal(sent.length, 1);
  const kept = m.morphTargetInfluences; kept[4] = .5; assert.deepEqual(wasm(b, m), [0, 0, 0, 0, .5, 0]); assert.deepEqual(sent.slice(1), [8]);
  m.morphTargetInfluences = [1, 2]; b.sync(); assert.deepEqual([...b.native.weights(m._id)], [1, 2, 0, 0, 0, 0]); m.morphTargetInfluences.push(3); assert.deepEqual(wasm(b, m), [1, 2, 3]); m.morphTargetInfluences.length = 0; b.sync(); assert.deepEqual([...b.native.weights(m._id)], [0, 0, 0, 0, 0, 0]);
  m.morphTargetInfluences = [.25, NaN, 1]; assert.deepEqual(wasm(b, m), [.25, 0, 1]); other.add(m); b.sync(); assert.deepEqual(wasm(c, m), [.25, 0, 1]); assert.equal(b.morphs.size, 1); other.remove(m); c.sync(); assert.equal(c.morphs.size, 0);
  m.morphTargetInfluences[0] = .75; const g = new R.Group(); s.add(g); g.add(m); assert.deepEqual(wasm(b, m), [.75, 0, 1]);
});

test('iki karıştırıcı ve kareler arasında durdurma', () => {
  const m = blob(R, 5), s = new R.Scene(), b = new Bridge(s); s.add(m); m.morphTargetInfluences[1] = .5; const clip = new R.AnimationClip('x', -1, [new R.NumberKeyframeTrack('.morphTargetInfluences', [0, 1], [0, 0, 0, 0, 0, 1, 1, 1, 1, 1])]);
  const [x, y] = [0, 1].map(() => new R.AnimationMixer(m)), a = x.clipAction(clip).play(); x.update(.5); assert.deepEqual(wasm(b, m), [.5, .5, .5, .5, .5]);
  y.clipAction(clip).play(); y.update(.25); near(m.morphTargetInfluences, Array(5).fill(.25), 1e-6, 'son yazan'); a.stop(); near(m.morphTargetInfluences, [0, .5, 0, 0, 0], 1e-6, 'özgün değer');
  x.uncacheAction(clip); assert.equal(x._driver.influences.size, 0); const again = x.clipAction(clip).play(); x.update(.25); near(wasm(b, m), Array(5).fill(.25), 1e-6, 'yeniden'); assert.equal(x._driver.meshes.length, 1); again.stop();
});

test('glTF: hedefler, adlar, ağırlıklar ve izler three.js ile eş', async () => {
  const { readFileSync } = await import('node:fs'), text = readFileSync(new URL('./yuz.gltf', import.meta.url), 'utf8'), { registerHooks } = await import('node:module'); globalThis.self ??= globalThis; globalThis.ProgressEvent ??= class {};
  registerHooks({ resolve: (name, context, next) => name === 'three' ? { url: new URL('../../bench/web/node_modules/three/build/three.core.js', import.meta.url).href, shortCircuit: true } : next(name, context) });
  const { GLTFLoader } = await import('../../bench/web/node_modules/three/examples/jsm/loaders/GLTFLoader.js'), sides = await Promise.all([new R.GLTFLoader().parseAsync(text), new GLTFLoader().parseAsync(text, '')]);
  const meshes = sides.map(s => { const out = []; s.scene.traverse(o => { if (o.isMesh) out.push(o); }); return out; }); assert.equal(meshes[0].length, 4);
  const same = what => meshes[0].forEach((m, i) => near(m.morphTargetInfluences, meshes[1][i].morphTargetInfluences, 1e-6, `${what} ${i}`)); same('başlangıç');
  meshes[0].forEach((m, i) => { assert.equal(m.name, meshes[1][i].name); assert.deepEqual(m.morphTargetDictionary, meshes[1][i].morphTargetDictionary); });
  const tracks = sides.map(s => s.animations[0].tracks.map(t => [t.name, t.ValueTypeName, t.values.length])); assert.deepEqual(tracks[0], tracks[1]);
  const mixers = sides.map(s => { const M = s === sides[0] ? R : T, m = new M.AnimationMixer(s.scene); m.clipAction(s.animations[0]).play(); return m; }); for (let k = 0; k < 9; k++) { for (const m of mixers) m.update(.3); same('kare ' + k); }
  assert.equal(meshes[0][0].geometry._opened, undefined, 'oynatmak geometriyi JS\'e kopyalamamalı');
  meshes[0].forEach((m, i) => { const g = m.geometry, h = meshes[1][i].geometry; assert.equal(g.morphTargetsRelative, true); assert.deepEqual(Object.keys(g.morphAttributes), Object.keys(h.morphAttributes)); for (const k in h.morphAttributes) h.morphAttributes[k].forEach((a, j) => near(g.morphAttributes[k][j].array, a.array, 0, k)); for (let v = 0; v < 3; v++) near(m.getVertexPosition(v, new R.Vector3()).toArray(), meshes[1][i].getVertexPosition(v, new T.Vector3()).toArray(), 1e-6, 'köşe'); });
});

test('glTF: aynı mesh\'i kullanan iki düğümün izi kendi yüzlerine gider', async () => {
  const { readFileSync } = await import('node:fs'), json = JSON.parse(readFileSync(new URL('./yuz.gltf', import.meta.url), 'utf8')); json.nodes[1].mesh = 0; const g = await new R.GLTFLoader().parseAsync(JSON.stringify(json)), m = new R.AnimationMixer(g.scene); m.clipAction(g.animations[0]).play(); m.update(1);
  const faces = []; g.scene.traverse(o => { if (o.isMesh) faces.push(o.morphTargetInfluences); }); near(faces[0], [1, .5], 1e-6, 'ilk'); near(faces[2], faces[3], 0, 'ikinci düğümün parçaları'); assert.notDeepEqual(faces[0], faces[2]);
});

// --- İnceleme bulguları ---
test('1: ağırlık okunurken çalışan başka köprü ya da karıştırıcı kaydı bozmaz', () => {
  const s = new R.Scene(), b = new Bridge(s), o = new R.Scene(), c = new Bridge(o), x = blob(R, 1), y = blob(R, 2), z = blob(R, 9); s.add(x, y); o.add(z); b.sync(); c.sync(); let k = 0;
  const busy = values => new Proxy(values, { get(t, p) { if (p === '0') { z.morphTargetInfluences[0] = ++k; c.sync(); } return Reflect.get(t, p); } }); x.morphTargetInfluences = busy([.5]); y.morphTargetInfluences = busy([.25, .75]); b.sync(); assert.deepEqual([...b.native.weights(x._id)], [.5]); assert.deepEqual([...b.native.weights(y._id)], [.25, .75]);
  const clip = v => new R.AnimationClip('c', -1, [new R.NumberKeyframeTrack('.morphTargetInfluences', [0, 1], [...v, ...v])]), rise = new R.AnimationClip('r', -1, [new R.NumberKeyframeTrack('.morphTargetInfluences', [0, 1], [...Array(9).fill(0), ...Array(9).fill(9)])]), inner = new R.AnimationMixer(z); inner.clipAction(rise).play();
  const m = blob(R, 2); let on = false; m.morphTargetInfluences = new Proxy([0, 0], { set(t, p, v) { t[p] = v; if (on && p === '0') { inner.update(.1); assert.equal(z.morphTargetInfluences[1], z.morphTargetInfluences[8]); } return true; } }); const mixer = new R.AnimationMixer(m); mixer.clipAction(clip([.25, .5])).play(); on = true; mixer.update(.1); on = false; assert.deepEqual([...m.morphTargetInfluences], [.25, .5]);
});

test('4: morph niteliği yerinde düzenlenir; ilk çizimden önce ve sonra', async () => {
  const { readFileSync } = await import('node:fs'), g = await new R.GLTFLoader().parseAsync(readFileSync(new URL('./yuz.gltf', import.meta.url), 'utf8')), meshes = []; g.scene.traverse(o => { if (o.isMesh) meshes.push(o); }); const s = new R.Scene(), b = new Bridge(s), sent = [], set = b.native.set_geometry.bind(b.native); b.native.set_geometry = (...a) => { sent.push(a.at(-1)[0][0]); return set(...a); };
  const a = meshes[0].geometry.morphAttributes.position[0]; a.setX(0, 9); a.needsUpdate = true; s.add(g.scene); b.sync(); assert.deepEqual(sent, [9]); b.sync(); assert.equal(sent.length, 1); a.setX(0, 8); a.needsUpdate = true; b.sync(); assert.deepEqual(sent, [9, 8]);
  meshes[0].geometry.morphAttributes.position[0] = a.clone(); b.sync(); assert.equal(sent.length, 3); meshes[0].geometry.morphTargetsRelative = false; b.sync(); assert.equal(sent.length, 4);
});

test('5: dört hedefli kübik iz dördey sayılmaz', async () => {
  const { readFileSync } = await import('node:fs'), json = JSON.parse(readFileSync(new URL('./yuz.gltf', import.meta.url), 'utf8')), bin = Buffer.from(json.buffers[0].uri.split(',')[1], 'base64'), out = Buffer.alloc(96); for (const k of [4, 16]) out.writeFloatLE(2, k * 4);
  json.bufferViews.push({ buffer: 0, byteOffset: bin.length, byteLength: 96 }, { buffer: 0, byteOffset: bin.length + 96, byteLength: 8 }); json.accessors.push({ bufferView: json.bufferViews.length - 2, componentType: 5126, count: 24, type: 'SCALAR' }, { bufferView: json.bufferViews.length - 1, componentType: 5126, count: 2, type: 'SCALAR' }); const times = Buffer.alloc(8); times.writeFloatLE(1, 4); json.buffers[0] = { byteLength: bin.length + 104, uri: 'data:application/octet-stream;base64,' + Buffer.concat([bin, out, times]).toString('base64') };
  for (const p of json.meshes[1].primitives) p.targets.push(...p.targets); json.animations[0] = { samplers: [{ input: json.accessors.length - 1, output: json.accessors.length - 2, interpolation: 'CUBICSPLINE' }], channels: [{ sampler: 0, target: { node: 1, path: 'weights' } }] };
  const g = await new R.GLTFLoader().parseAsync(JSON.stringify(json)), [track] = g.animations[0].tracks; assert.deepEqual([...track.createInterpolant().evaluate(.5)], [2, 0, 0, 0]); const m = new R.AnimationMixer(g.scene); m.clipAction(g.animations[0]).play(); m.update(.5); const face = g.scene.getObjectByName(track.name.split('.')[0]); assert.deepEqual(face.morphTargetInfluences, [2, 0, 0, 0]);
});

test('6: hedef sayısı tutmayan glTF', async () => {
  const { readFileSync } = await import('node:fs'), text = readFileSync(new URL('./yuz.gltf', import.meta.url), 'utf8'), load = async edit => { const j = JSON.parse(text); edit(j); return new R.GLTFLoader().parseAsync(JSON.stringify(j)); }, warn = console.warn; console.warn = () => {};
  try {
    await assert.rejects(load(j => { j.accessors.find(a => a.type === 'SCALAR' && a.count === 6).count = 3; }), /target count/); const uneven = await load(j => { j.meshes[0].primitives[1].targets.pop(); }); assert.ok(uneven.warnings.some(w => /numbers of morph targets/.test(w)));
    const long = await load(j => { j.nodes[0].weights = [1, 2, 3]; }); long.scene.traverse(o => { if (o.isMesh) assert.equal(o.morphTargetInfluences.length, 2); }); const empty = await load(j => { delete j.nodes[0].mesh; }); assert.ok(empty.warnings.some(w => /morph/i.test(w)));
  } finally { console.warn = warn; }
});

test('9: oynarken değişen dizi, bağlanan diziyi değiştirmez', () => {
  const [a, b] = [R, T].map(M => { const m = blob(M, 1), x = new M.AnimationMixer(m), act = x.clipAction(new M.AnimationClip('c', -1, [new M.NumberKeyframeTrack('.morphTargetInfluences', [0, 1], [0, 1])])).play(), old = m.morphTargetInfluences, log = []; x.update(.25); m.morphTargetInfluences = [.9]; x.update(.25); log.push(old[0], m.morphTargetInfluences[0]); act.stop(); log.push(old[0], m.morphTargetInfluences[0]); act.play(); x.update(.5); log.push(old[0], m.morphTargetInfluences[0]); return log; }); near(a, b, 1e-6, 'eski, yeni');
});

test('10: dinleyicide durdurulan, bırakılan ve yerine başlatılan eylem', () => {
  for (const act of [a => a.stop(), (a, next) => { a.stop(); a.getMixer().uncacheAction(a.getClip()); next(); }]) {
    const [a, b] = [R, T].map(M => { const m = blob(M, 5), x = new M.AnimationMixer(m), clip = (n, v, t = [0, 1]) => new M.AnimationClip(n, 1, [new M.NumberKeyframeTrack('.morphTargetInfluences', t, t.flatMap((_, i) => Array(5).fill(v[i])))]), first = x.clipAction(clip('ilk', [0, 1])).setLoop(M.LoopOnce).play(); x.clipAction(clip('ikinci', [.25, .25])).play(); x.addEventListener('finished', e => act(first, () => x.clipAction(clip('üçüncü', [3, 3])).play())); const log = []; for (let i = 0; i < 4; i++) { x.update(.5); log.push(m.morphTargetInfluences[0]); } if (act.length > 1) log.splice(1, 1); return log; }); near(a, b, 1e-6, String(act));   // kendi olayında bırakılan eylem o karede sayılmaz, three.js sayar
  }
});
