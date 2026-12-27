// Hakem: gerçek three.js (bench/web/node_modules). Çizici gerekmez; `Bridge` wasm sahnesini doğrudan besler.
import test from 'node:test'; import assert from 'node:assert/strict';
import * as R from '../index.js'; import { Bridge } from '../src/bridge.js';
import * as T from '../../bench/web/node_modules/three/build/three.core.js';

function rng(seed) { let s = seed >>> 0; return () => (s = (Math.imul(s, 1664525) + 1013904223) >>> 0) / 2 ** 32; }
const near = (a, b, e, what) => { assert.equal(a.length, b.length, what); for (let i = 0; i < a.length; i++) assert.ok(Math.abs(a[i] - b[i]) <= e * (1 + Math.abs(b[i])), `${what}[${i}]: ${a[i]} != ${b[i]}`); };
const world = (b, n) => { const m = [...b.native.world(n._id)]; return [m[0], m[1], m[2], 0, m[3], m[4], m[5], 0, m[6], m[7], m[8], 0, m[9], m[10], m[11], 1]; };

test('dönüşüm işlemleri three.js ile aynı sonucu verir', () => {
  const r = rng(7), v = () => (r() - .5) * 8, orders = ['XYZ', 'YXZ', 'ZXY', 'ZYX', 'YZX', 'XZY'];
  const steps = [
    (o, [a, b, c]) => o.position.set(a, b, c), (o, [a]) => { o.position.x += a; }, (o, [a]) => { o.rotation.y = a; }, (o, [a, b, c]) => o.rotation.set(a, b, c), (o, [a]) => { o.rotation.x += a; },
    (o, [a, b, c], M) => o.quaternion.setFromAxisAngle(new M.Vector3(a, b, c).normalize(), a), (o, [a]) => { o.quaternion.x = a / 9; o.quaternion.normalize(); }, (o, [a]) => o.rotateY(a), (o, [a]) => o.rotateZ(a),
    (o, [a, b, c]) => o.scale.set(1 + a * a, 1 + b * b, 1 + c * c), (o, [a]) => o.scale.setScalar(.5 + a * a), (o, [a, b, c]) => o.lookAt(a, b, c), (o, [a]) => o.translateX(a), (o, [a, b, c, k]) => { o.rotation.order = orders[k]; },
    (o, [a, b, c, k]) => o.rotation.reorder(orders[k]), (o, [a, b, c], M) => o.applyMatrix4(new M.Matrix4().makeRotationX(a).setPosition(b, c, a)), (o, [a, b], M) => o.quaternion.slerp(new M.Quaternion().setFromEuler(new M.Euler(a, b, 0)), .3),
    (o, [a, b, c], M) => o.position.add(new M.Vector3(a, b, c)).multiplyScalar(.9), (o, [a, b, c], M) => o.rotation.setFromVector3(new M.Vector3(a, b, c), 'ZYX'), (o, [a, b, c], M) => { o.matrix.makeTranslation(a, b, c); o.matrix.decompose(o.position, o.quaternion, o.scale); },
  ];
  const scene = new R.Scene(), bridge = new Bridge(scene), mine = [], real = [];
  for (let i = 0; i < 12; i++) { mine.push(new R.Object3D()); real.push(new T.Object3D()); if (i % 4) { mine[i - 1].add(mine[i]); real[i - 1].add(real[i]); } else scene.add(mine[i]); }
  for (let k = 0; k < 3000; k++) {
    const i = Math.floor(r() * 12), s = steps[Math.floor(r() * steps.length)], a = [v(), v(), v(), Math.floor(r() * 6)]; s(mine[i], a, R); s(real[i], a, T); if (k % 50 === 0) for (const n of [mine[i], real[i]]) n.scale.set(1, 1, 1);
    const [m, t] = [mine[i], real[i]]; near(m.position.toArray(), t.position.toArray(), 1e-12, 'konum'); near(m.scale.toArray(), t.scale.toArray(), 1e-12, 'ölçek'); near(m.quaternion.toArray(), t.quaternion.toArray(), 1e-12, 'dördey ' + s); near(m.rotation.toArray().slice(0, 3), t.rotation.toArray().slice(0, 3), 1e-12, 'açı ' + s); assert.equal(m.rotation.order, t.rotation.order);
    if (k % 20 === 0) { bridge.sync(); t.updateWorldMatrix(true, false); near(m.matrixWorld.elements, t.matrixWorld.elements, 1e-9, 'JS dünya'); near(world(bridge, m), t.matrixWorld.elements, 3e-4, 'wasm dünya'); }
  }
});

test('rastgele ağaç düzenlemeleri iki sahnede de wasm ile eş kalır', () => {
  const r = rng(99), pick = a => a[Math.floor(r() * a.length)], g = new R.BoxGeometry(), mats = [new R.MeshBasicMaterial(), new R.MeshStandardMaterial()], scenes = [new R.Scene(), new R.Scene()], bridges = scenes.map(s => new Bridge(s));
  const all = Array.from({ length: 60 }, (_, i) => i % 3 ? new R.Mesh(g, pick(mats)) : new R.Group()), under = (a, b) => { for (let p = b; p; p = p.parent) if (p === a) return true; return false; };
  for (let round = 0; round < 1500; round++) {
    for (let k = Math.floor(r() * 6); k >= 0; k--) {
      const n = pick(all), p = r() < .25 ? pick(scenes) : pick(all), what = r();
      if (what < .5) { if (!under(n, p)) p.add(n); } else if (what < .6) { if (!under(n, p)) p.attach(n); } else if (what < .75) n.removeFromParent(); else if (what < .78) n.clear(); else if (what < .85) n.visible = r() < .7; else if (what < .87) pick(scenes).position.x = r(); else if (what < .9 && n.isMesh) n.material = pick(mats); else n.position.set(r(), r(), r());
    }
    const order = r() < .5 ? [0, 1] : [1, 0]; for (const i of order) if (r() < .8) bridges[i].sync();
    if (round % 5) continue; for (const b of bridges) b.sync();
    scenes.forEach((s, i) => {
      const b = bridges[i], nodes = []; let shown = 0; s.traverse(n => { if (n !== s) nodes.push(n); }); s.traverseVisible(n => { if (n.isMesh) shown++; }); const [count, , , , visible] = b.native.counts();
      assert.equal(count, nodes.length + (b.rooted ? 1 : 0)); assert.equal(b.count, nodes.length); assert.equal(visible, shown, 'görünen'); assert.equal(new Set(nodes.map(n => n._id)).size, nodes.length);
      for (const n of nodes) { assert.equal(n._bridge, b); near(world(b, n), n.matrixWorld.elements, 2e-4, 'dünya'); }
    });
    for (const n of all) { let p = n; while (p.parent) p = p.parent; if (!p.isScene) { assert.equal(n._bridge, null); assert.equal(n._id, -1); } }
  }
  for (const s of scenes) s.clear(); for (const b of bridges) { b.sync(); assert.equal(b.count, 0); } for (const m of [g, ...mats]) for (const h of m._homes) assert.equal(h.deref()?.uses ?? 0, 0);
});

test('ebeveyn ile çocuk aynı karede yer değiştirebilir', () => {
  const s = new R.Scene(), b = new Bridge(s), a = new R.Group(), c = new R.Group(); a.position.x = 1; c.position.y = 2; s.add(a); a.add(c); b.sync();
  s.add(c); c.add(a); b.sync(); near(world(b, a), a.matrixWorld.elements, 0, 'a'); assert.deepEqual([a.matrixWorld.elements[12], a.matrixWorld.elements[13]], [1, 2]);
  assert.equal(a.add(c), a); assert.equal(c.parent, s);   // döngü reddedilir
});

test('dispose GPU kopyasını, son kullanan gidince bırakır', () => {
  const s = new R.Scene(), b = new Bridge(s), counts = () => { b.sync(); return [...b.native.counts()].slice(0, 4); };
  const image = () => new R.DataTexture(new Uint8Array(16).fill(9), 2, 2), t = image(); t.needsUpdate = true;
  const make = () => new R.Mesh(new R.SphereGeometry(), new R.MeshStandardMaterial({ map: t })); const x = make(), y = make(); s.add(x, y); assert.deepEqual(counts(), [2, 2, 2, 1]);
  x.geometry.dispose(); assert.deepEqual(counts(), [2, 2, 2, 1]); s.remove(x); assert.deepEqual(counts(), [1, 1, 2, 1]);
  x.material.dispose(); t.dispose(); assert.deepEqual(counts(), [1, 1, 2, 1]); s.remove(y); y.geometry.dispose(); y.material.dispose(); assert.deepEqual(counts(), [0, 0, 2, 0]); assert.equal(b.textures.size, 0);
  for (let i = 0; i < 50; i++) { const m = make(); m.material.map = image(); m.material.map.needsUpdate = true; s.add(m); b.sync(); s.remove(m); m.geometry.dispose(); m.material.dispose(); m.material.map.dispose(); }
  b.sync(); assert.equal(b.pools.geometry.next, 2); assert.equal(b.pools.material.next, 2); assert.ok(b.pools.texture.next <= 2);
});

test('geometri içeriği değişince yalnız o geometri yüklenir', () => {
  const s = new R.Scene(), b = new Bridge(s), g = new R.BufferGeometry(), other = new R.Mesh(new R.BoxGeometry()); let n = 0; const real = b.native.set_geometry; b.native.set_geometry = function (...a) { n++; return real.apply(this, a); };
  g.setAttribute('position', new R.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0], 3)); g.computeVertexNormals(); s.add(new R.Mesh(g), other); b.sync(); assert.equal(n, 2); b.sync(); assert.equal(n, 2);
  g.attributes.position.setX(1, 5); g.attributes.position.needsUpdate = true; b.sync(); assert.equal(n, 3); g.setIndex([0, 1, 2]); b.sync(); assert.equal(n, 4); g.setIndex(null); b.sync(); assert.equal(n, 5); g.deleteAttribute('uv'); b.sync(); assert.equal(n, 5);
  g.setIndex([0, 1, 7]); assert.throws(() => b.sync(), /index exceeds/); g.setIndex([0, 1, 2]); b.sync();
});

test('değişmeyen kare hiçbir düğüm ya da malzeme aktarmaz', () => {
  const s = new R.Scene(), b = new Bridge(s), m = new R.MeshStandardMaterial(), list = Array.from({ length: 500 }, () => new R.Mesh(new R.BoxGeometry(), m)); s.add(...list); b.sync(); const calls = [];
  for (const k of ['add', 'remove', 'set_transforms', 'set_materials', 'set_parents', 'set_flags', 'set_meshes', 'set_geometry', 'set_texture']) b.native[k] = c => { calls.push([k, c]); };
  b.sync(); assert.deepEqual(calls, []); list[3].position.x = 2; list[3].rotation.y = 1; m.color.set('red'); m.color.g = .5; b.sync(); assert.deepEqual(calls, [['set_transforms', 1], ['set_materials', 1]]);
});

test('malzeme: setValues, atama, kopya ve uyarılar', t => {
  const said = []; t.mock.method(console, 'warn', m => said.push(m)); const m = new R.MeshStandardMaterial({ color: 0xff0000, roughness: .25, emissive: 'blue', wireframe: true, olmayan: 1 });
  assert.equal(m.color.getHex(), 0xff0000); assert.equal(m.emissive.getHex(), 0x0000ff); assert.equal(m.wireframe, true); assert.ok(said.some(x => x.includes('wireframe'))); assert.ok(said.some(x => x.includes('has no')));
  const c = new R.Color(0x00ff00); m.color = c; assert.notEqual(m.color, c); assert.equal(m.color.getHex(), 0x00ff00); const k = m.clone(); k.color.set(1); assert.equal(m.color.getHex(), 0x00ff00); assert.equal(k.roughness, .25); assert.equal(m.color.clone().constructor, R.Color);
  assert.throws(() => new R.Mesh(new R.BoxGeometry(), [m]), /tek malzeme/); assert.throws(() => new R.Mesh(new R.BoxGeometry(), {}), TypeError);
});

test('Raycaster three.js ile aynı isabetleri verir', () => {
  const build = M => { const s = new M.Scene(), cam = new M.PerspectiveCamera(50, 1.5, .1, 100), r = rng(5); cam.position.set(1, 2, 9); cam.lookAt(0, 0, 0); for (let i = 0; i < 40; i++) { const m = new M.Mesh(i % 2 ? new M.TorusKnotGeometry(.5, .2) : new M.IcosahedronGeometry(.7, 1), new M.MeshBasicMaterial()); m.name = 'm' + i; m.position.set((r() - .5) * 8, (r() - .5) * 6, (r() - .5) * 6); m.rotation.set(r() * 6, r() * 6, 0); s.add(m); }
    s.updateMatrixWorld?.(); cam.updateMatrixWorld?.(); const out = []; for (let i = 0; i < 80; i++) { const c = new M.Raycaster(); c.setFromCamera(new M.Vector2(r() * 2 - 1, r() * 2 - 1), cam); out.push(...c.intersectObjects(s.children).map(h => [h.object.name, h.faceIndex, h.distance.toFixed(9), h.point.toArray().map(v => v.toFixed(9)).join()])); } return out; };
  const a = build(R), b = build(T); assert.ok(a.length > 20); assert.deepEqual(a, b);
});

test('glTF: ağaç, adlar, malzeme, ışık ve kamera', async t => {
  t.mock.method(console, 'warn', () => {}); const bin = new Uint8Array(new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0]).buffer), uri = 'data:application/octet-stream;base64,' + Buffer.from(bin).toString('base64');
  const json = { asset: { version: '2.0' }, extensionsUsed: ['KHR_lights_punctual'], extensions: { KHR_lights_punctual: { lights: [{ type: 'point', intensity: 7, range: 3, color: [1, .5, 0] }] } }, scene: 0, scenes: [{ name: 'Sahne', nodes: [0] }],
    nodes: [{ name: 'Kök', translation: [1, 2, 3], children: [1, 2, 3], extras: { x: 1 } }, { name: 'Üçgen', mesh: 0, scale: [2, 2, 2] }, { name: 'Lamba', extensions: { KHR_lights_punctual: { light: 0 } } }, { name: 'Göz', camera: 0 }],
    cameras: [{ type: 'perspective', perspective: { yfov: 1, znear: .5, zfar: 50, aspectRatio: 2 } }], meshes: [{ primitives: [{ attributes: { POSITION: 0 }, material: 0 }] }], materials: [{ name: 'Boya', doubleSided: true, alphaMode: 'BLEND', pbrMetallicRoughness: { baseColorFactor: [1, .5, .25, .5], roughnessFactor: .3, metallicFactor: .1 } }],
    buffers: [{ uri, byteLength: 36 }], bufferViews: [{ buffer: 0, byteLength: 36 }], accessors: [{ bufferView: 0, componentType: 5126, count: 3, type: 'VEC3', min: [0, 0, 0], max: [1, 1, 0] }], animations: [] };
  const g = await new R.GLTFLoader().parseAsync(JSON.stringify(json)), m = g.scene.getObjectByName('Üçgen'); assert.equal(g.scene.name, 'Sahne'); assert.equal(g.scene.getObjectByName('Kök').userData.x, 1); assert.ok(m.isMesh); assert.equal(m.material.name, 'Boya');
  assert.equal(m.material.transparent, true); assert.equal(m.material.side, R.DoubleSide); near([m.material.opacity, m.material.roughness, m.material.color.g], [.5, .3, .5], 1e-6, 'malzeme'); near(m.matrixWorld.elements.slice(12, 15), [1, 2, 3], 0, 'konum'); assert.deepEqual([...m.geometry.attributes.position.array], [0, 0, 0, 1, 0, 0, 0, 1, 0]);
  const lamp = g.scene.getObjectByName('Lamba').children[0]; assert.ok(lamp.isPointLight); assert.deepEqual([lamp.intensity, lamp.distance], [7, 3]); near([g.cameras[0].fov], [180 / Math.PI], 1e-6, 'kamera'); assert.equal(g.cameras[0].parent.name, 'Göz');
  const s = new R.Scene(), b = new Bridge(s); s.add(g.scene); b.sync(); near(world(b, m), m.matrixWorld.elements, 1e-6, 'dünya'); const hit = new R.Raycaster(new R.Vector3(1.4, 2.4, 9), new R.Vector3(0, 0, -1)).intersectObject(s); assert.equal(hit[0].object, m);
});
