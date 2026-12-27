// Animasyon ve iskelet. Hakem: gerçek three.js; aynı işlemler iki tarafa da uygulanır.
import test from 'node:test'; import assert from 'node:assert/strict';
import * as R from '../index.js'; import { Bridge } from '../src/bridge.js';
import * as T from '../../bench/web/node_modules/three/build/three.core.js';
import * as SkeletonUtils from './SkeletonUtils.js';

function rng(seed) { let s = seed >>> 0; return () => (s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 2 ** 32; }
const near = (a, b, e, what) => { assert.equal(a.length, b.length, what); for (let i = 0; i < a.length; i++) assert.ok(Math.abs(a[i] - b[i]) <= e * (1 + Math.abs(b[i])), `${what}[${i}]: ${a[i]} != ${b[i]}`); };
const world = (b, n) => { const m = [...b.native.world(n._id)]; return [m[0], m[1], m[2], 0, m[3], m[4], m[5], 0, m[6], m[7], m[8], 0, m[9], m[10], m[11], 1]; };
const BONES = 9;
/** Zincir + dallar; aynı tohum iki kütüphanede aynı iskeleti ve klipleri verir. */
function rig(M, seed = 4) {
  const r = rng(seed), root = new M.Group(), bones = []; root.name = 'kök';
  for (let i = 0; i < BONES; i++) { const b = new M.Bone(); b.name = 'k' + i; b.position.set(r(), 1, r()); b.rotation.set(r(), r(), r()); (i === 0 ? root : bones[Math.floor(r() * i)]).add(b); bones.push(b); }
  const q = () => new M.Quaternion(r() - .5, r() - .5, r() - .5, r() - .5).normalize().toArray(), keys = n => { let t = 0; return Float32Array.from({ length: n }, () => (t += .05 + r() * .3) - .05); };
  const clip = (name, list) => new M.AnimationClip(name, -1, list), shared = keys(12);
  const turn = (i, times, mode) => new M.QuaternionKeyframeTrack(`k${i}.quaternion`, times, [...times].flatMap(q), mode), move = (i, prop, times, mode) => new M.VectorKeyframeTrack(`k${i}.${prop}`, times, [...times].flatMap(() => [r() + .5, r() + .5, r() + .5]), mode);
  const clips = [clip('a', [...Array(BONES).keys()].map(i => turn(i, shared)).concat(move(0, 'position', shared), move(3, 'scale', keys(5)))), clip('b', [turn(0, keys(7)), turn(2, keys(4), M.InterpolateDiscrete), move(1, 'position', keys(6), M.InterpolateSmooth), move(0, 'position', keys(3))]), clip('c', [turn(5, shared), move(5, 'position', keys(2)), new M.BooleanKeyframeTrack('k4.visible', [0, .4, .9], [true, false, true])])];
  return { root, bones, clips };
}
const same = (a, b, what, e = 2e-6) => a.bones.forEach((n, i) => { const t = b.bones[i]; near(n.position.toArray(), t.position.toArray(), e, `${what} ${n.name} konum`); near(n.scale.toArray(), t.scale.toArray(), e, `${what} ${n.name} ölçek`); assert.ok(Math.abs(n.quaternion.dot(t.quaternion)) > 1 - 1e-6, `${what} ${n.name} dönüş ${n.quaternion.toArray()} ${t.quaternion.toArray()}`); assert.equal(n.visible, t.visible, what); });

// Elle yazma yalnız konum ve ölçekte sınanır: ağırlığı sıfır dönüşte three.js aynı dördeyi kare kare ± işaretle yazar ve elle yazılanı rastlantıyla ezer.
test('karıştırıcı, rastgele eylem sırasında three.js ile aynı duruşu verir', () => {
  for (let seed = 1; seed <= 12; seed++) {
    const r = rng(seed * 31), sides = [R, T].map(M => { const g = rig(M, seed), mixer = new M.AnimationMixer(g.root), log = []; for (const type of ['loop', 'finished']) mixer.addEventListener(type, e => log.push([type, e.action.getClip().name, e.loopDelta])); return { M, ...g, mixer, log, act: i => mixer.clipAction(g.clips[i]) }; });
    const scene = new R.Scene(), bridge = new Bridge(scene); if (seed % 3) scene.add(sides[0].root);
    for (let step = 0; step < 250; step++) {
      const k = Math.floor(r() * 14), i = Math.floor(r() * 3), j = (i + 1) % 3, x = r(), y = r();
      for (const s of sides) { const a = s.act(i), M = s.M;
        [() => a.play(), () => a.stop(), () => a.fadeIn(x), () => a.fadeOut(x), () => a.play().crossFadeFrom(s.act(j), x, y < .5), () => a.setEffectiveWeight(x), () => a.setEffectiveTimeScale(x * 3 - 1), () => a.setLoop([M.LoopOnce, M.LoopRepeat, M.LoopPingPong][Math.floor(x * 3)], y < .5 ? 2 : Infinity), () => { a.clampWhenFinished = x < .5; }, () => a.reset(), () => { a.time = x; }, () => a.startAt(s.mixer.time + x), () => { if (x < .15) s.mixer.stopAllAction(); else if (x < .3) s.mixer.uncacheClip(s.clips[i]); }, () => { s.bones[i].position.x += x; s.bones[j].scale.y = y; }][k](); }
      const dt = r() < .1 ? -r() * .2 : r() * .15; for (const s of sides) s.mixer.update(dt); if (step % 5 === 0) same(sides[0], sides[1], `tohum ${seed} adım ${step} işlem ${k}`);
      if (seed % 3 && step % 9 === 0) { bridge.sync(); sides[1].root.updateMatrixWorld(true); sides[0].bones.forEach((n, i) => near(world(bridge, n), sides[1].bones[i].matrixWorld.elements, 5e-4, `tohum ${seed} adım ${step} wasm ${n.name}`)); }
    }
    assert.deepEqual(sides[0].log, sides[1].log); assert.ok(sides[0].log.length > 5);
  }
});

test('ek (additive) katman three.js ile eş', () => {
  const [a, b] = [R, T].map(M => { const g = rig(M, 8), mixer = new M.AnimationMixer(g.root); M.AnimationUtils?.makeClipAdditive?.(g.clips[1]); if (M === T) T.AnimationUtils.makeClipAdditive; mixer.clipAction(g.clips[0]).play(); mixer.clipAction(g.clips[1]).setEffectiveWeight(.6).play(); mixer.clipAction(g.clips[2], undefined, M.AdditiveAnimationBlendMode).setEffectiveWeight(.3).play(); return { ...g, mixer }; });
  for (let i = 0; i < 60; i++) { a.mixer.update(.031); b.mixer.update(.031); same(a, b, 'ek ' + i, 4e-6); }
});

test('elle yazma, o karede animasyonu ezer; sonraki güncelleme geri alır', () => {
  const g = rig(R), s = new R.Scene(), b = new Bridge(s), m = new R.AnimationMixer(g.root); s.add(g.root); m.clipAction(g.clips[0]).play(); m.update(.1); const [k] = g.bones, y = k.position.y; k.position.x = 42; b.sync(); near(world(b, k).slice(12, 14), [42, y], 1e-6, 'ezme'); assert.equal(k.position.y, y); m.update(.1); assert.notEqual(k.position.x, 42); b.sync(); near(world(b, k)[12] === undefined ? [] : [world(b, k)[12]], [k.position.x], 1e-6, 'geri');
  const before = k.matrixWorld.clone(); m.update(.1); assert.notDeepEqual(k.matrixWorld.elements, before.elements); const c = k.clone(false); assert.deepEqual(c.position.toArray(), k.position.toArray()); assert.equal(c._driver, null);
});

test('okunmayan kemik JS\'e hiç aktarılmaz', () => {
  const g = rig(R), s = new R.Scene(), b = new Bridge(s), m = new R.AnimationMixer(g.root); s.add(g.root); m.clipAction(g.clips[0]).play(); m.update(.1); b.sync(); let reads = 0, moved = 0; const d = m._driver, read = d.read; d.read = n => { reads++; read.call(d, n); }; const set = b.native.set_transforms; b.native.set_transforms = n => { moved += n; set.call(b.native, n); };
  const first = b.native.world(g.bones[4]._id); for (let i = 0; i < 20; i++) { m.update(.03); b.sync(); } assert.deepEqual([reads, moved], [0, 0]); assert.notDeepEqual(b.native.world(g.bones[4]._id), first); g.bones[4].matrixWorld; assert.ok(reads > 0); near(world(b, g.bones[4]), g.bones[4].matrixWorld.elements, 1e-5, 'dünya');
});

test('iki karıştırıcı, sahneden çıkıp girme, iki sahne', () => {
  const [a, t] = [R, T].map(M => { const g = rig(M, 6), x = new M.AnimationMixer(g.root), y = new M.AnimationMixer(g.root); x.clipAction(g.clips[0]).play(); y.clipAction(g.clips[1]).play(); return { ...g, x, y }; }); const one = new R.Scene(), two = new R.Scene(), p = new Bridge(one), q = new Bridge(two); one.add(a.root);
  for (let i = 0; i < 60; i++) { for (const g of [a, t]) { g.x.update(.04); g.y.update(.05); } same(a, t, 'iki ' + i, 4e-6); if (i === 20) two.add(a.root); if (i === 35) a.root.removeFromParent(); if (i === 40) one.add(a.root); p.sync(); q.sync(); const b = a.root.parent === one ? p : a.root.parent === two ? q : null; if (b) for (const n of a.bones) near(world(b, n), n.matrixWorld.elements, 2e-5, `dünya ${i}`); }
  one.clear(); p.sync(); a.x.update(.1); p.sync(); assert.equal(p.drivers.size, 0);
});

/** Kutu + iskelet ağırlıkları. */
function skinned(M, seed = 4) { const g = rig(M, seed), r = rng(3), geo = new M.BoxGeometry(2, 9, 2, 3, 8, 3), n = geo.attributes.position.count, idx = [], w = []; for (let i = 0; i < n; i++) { idx.push(...[0, 0, 0, 0].map(() => Math.floor(r() * BONES))); w.push(r(), r(), r(), r()); } geo.setAttribute('skinIndex', new M.Uint16BufferAttribute(idx, 4)); geo.setAttribute('skinWeight', new M.Float32BufferAttribute(w, 4));
  const mesh = new M.SkinnedMesh(geo, new M.MeshBasicMaterial()); mesh.normalizeSkinWeights(); mesh.position.set(1, 2, 3); g.root.add(mesh); g.root.updateMatrixWorld(true); mesh.bind(new M.Skeleton(g.bones)); return { ...g, mesh }; }

test('SkinnedMesh: köşe, sınır, ışın ve pose() three.js ile eş', () => {
  const [a, t] = [skinned(R), skinned(T)]; for (const g of [a, t]) { g.m = new (g === a ? R : T).AnimationMixer(g.root); g.m.clipAction(g.clips[0]).play(); g.m.update(.7); g.root.updateMatrixWorld(true); g.mesh.skeleton.update(); }
  for (let i = 0; i < 60; i += 7) near(a.mesh.getVertexPosition(i, new R.Vector3()).toArray(), t.mesh.getVertexPosition(i, new T.Vector3()).toArray(), 2e-5, 'köşe ' + i);
  a.mesh.computeBoundingSphere(); t.mesh.computeBoundingSphere(); near([a.mesh.boundingSphere.radius], [t.mesh.boundingSphere.radius], 1e-4, 'küre'); const c = t.mesh.localToWorld(t.mesh.boundingSphere.center.clone()), hit = (M, g) => new M.Raycaster(new M.Vector3(c.x, c.y, 60), new M.Vector3(0, 0, -1)).intersectObject(g.mesh).map(h => [h.faceIndex, h.distance.toFixed(2)]); assert.deepEqual(hit(R, a), hit(T, t));
  a.m.stopAllAction(); t.m.stopAllAction(); for (const g of [a, t]) { g.bones[2].rotation.x = 1; g.mesh.pose(); g.root.updateMatrixWorld(true); } a.bones.forEach((b, i) => near(b.matrixWorld.elements, t.bones[i].matrixWorld.elements, 1e-6, 'pose'));
});

test('iskelet kayıtları: paylaşım, kopya, bırakma', () => {
  const a = skinned(R), s = new R.Scene(), b = new Bridge(s), sets = [], links = []; const { set_skin, set_mesh_skin } = b.native; b.native.set_skin = (id, j, m) => { sets.push([id, j.length]); set_skin.call(b.native, id, j, m); }; b.native.set_mesh_skin = (id, k) => { links.push(k); set_mesh_skin.call(b.native, id, k); };
  const twin = new R.SkinnedMesh(a.mesh.geometry, a.mesh.material); twin.bind(a.mesh.skeleton, a.mesh.bindMatrix); a.root.add(twin); s.add(a.root); b.sync(); assert.deepEqual([sets, links], [[[0, BONES]], [0, 0]]); b.sync(); assert.equal(sets.length, 1);
  const copy = SkeletonUtils.clone(a.root); s.add(copy); b.sync(); assert.equal(sets.length, 3); const kid = copy.getObjectByName('k3'); assert.notEqual(kid, a.bones[3]); assert.ok(copy.children.some(c => c.isSkinnedMesh && c.skeleton.bones.includes(kid)));
  a.bones[0].removeFromParent(); s.add(a.bones[0]); b.sync(); assert.equal(sets.length, 3); s.remove(copy); b.sync(); assert.deepEqual(sets.slice(3).map(x => x[1]), [0, 0]); assert.equal(b.pools.skin.free.length, 2);   // SkeletonUtils her mesh'e ayrı iskelet verir s.clear(); b.sync(); assert.equal(b.skins.size, 0);
});
