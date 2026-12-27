// Tipler çalışan API'yle birebir örtüşür: her sınıfın görünen üyeleri `keyof` ile iki yönde karşılaştırılır. Derleyici: tsc.
import test from 'node:test'; import assert from 'node:assert/strict';
import fs from 'node:fs'; import path from 'node:path'; import { spawnSync } from 'node:child_process';
import * as R from '../index.js';
const here = import.meta.dirname, tsc = dir => { const r = spawnSync(process.execPath, [path.join(here, '../node_modules/typescript/bin/tsc'), '-p', path.join(here, 'tip', dir)], { encoding: 'utf8' }); assert.equal(r.stdout.trim(), '', dir); assert.equal(r.status, 0, r.stderr); };

/** `_` ile başlamayan üyeler; Object.prototype sayılmaz. */
function members(o) { const out = new Set(); for (let p = o; p !== null && p !== Object.prototype; p = Object.getPrototypeOf(p)) for (const k of Object.getOwnPropertyNames(p)) if (!k.startsWith('_') && k !== 'constructor') out.add(k); return [...out].sort(); }

/** Yeni nesnedeki değer, bildirilen türe atanabilmeli: ilkel değer olduğu gibi, nesne sınıfının adıyla. */
function values(type, o) {
  let out = ''; for (const k of members(o)) {
    if (o.isMaterial && k === 'needsUpdate') continue;   // yalnız yazılır
    const v = o[k], at = `${type}[${JSON.stringify(k)}]`, name = v?.constructor?.name, exact = name !== undefined && R[name] === v.constructor;
    if (typeof v === 'function') out += `null! as ${at} satisfies Function;\n`; else if (v === null || v === undefined || typeof v !== 'object') out += `${typeof v === 'number' && !Number.isFinite(v) ? 'NaN' : v === undefined ? 'undefined' : JSON.stringify(v)} satisfies ${at};\n`;
    else if (exact) out += `(null! as R.${name}) satisfies ${at};\n`; else if (Array.isArray(v)) out += `[] satisfies ${at};\n`;
  } return out;
}

test('sınıfların tipleri çalışan üyelerle birebir aynı', () => {
  globalThis.document ??= { createElement: () => ({ width: 1, height: 1 }) };
  const skeleton = new R.Skeleton([new R.Bone()]), skinned = new R.SkinnedMesh(), action = new R.AnimationMixer(new R.Group()).clipAction(new R.AnimationClip('a', 1, [])); skinned.bind(skeleton);
  const objects = { Object3D: new R.Object3D(), Group: new R.Group(), Mesh: new R.Mesh(), Scene: new R.Scene(), PerspectiveCamera: new R.PerspectiveCamera(), AmbientLight: new R.AmbientLight(), DirectionalLight: new R.DirectionalLight(), PointLight: new R.PointLight(), Bone: new R.Bone(), SkinnedMesh: skinned, Skeleton: skeleton,
    Material: new R.Material(), MeshBasicMaterial: new R.MeshBasicMaterial(), MeshStandardMaterial: new R.MeshStandardMaterial(), WebGPURenderer: new R.WebGPURenderer(), TextureLoader: new R.TextureLoader(), GLTFLoader: new R.GLTFLoader(), HDRLoader: new R.HDRLoader(), AnimationAction: action };
  const table = (type, keys) => `({ ${keys.map(k => JSON.stringify(k) + ': 1').join(', ')} }) satisfies Record<Exclude<${type}, \`_\${string}\`>, 1>;\n`, light = [['DirectionalLight', objects.DirectionalLight], ['PointLight', objects.PointLight]];
  let text = "// tipler.test.js üretir.\nimport * as R from 'rustgen';\n" + table('keyof typeof R', Object.keys(R)); const untyped = { TextureLoader: ['parse'] };   // three.js'in boş gövdeli metodu, @types/three'de de yok
  for (const [name, o] of Object.entries(objects)) text += table(`keyof R.${name}`, members(o).filter(k => !untyped[name]?.includes(k))) + (name in untyped ? '' : values(`R.${name}`, o));
  for (const [name, l] of light) text += table(`keyof R.${name}['shadow']`, members(l.shadow)) + table(`keyof R.${name}['shadow']['camera']`, members(l.shadow.camera)); text += table("keyof R.WebGPURenderer['info']['render']", Object.keys(objects.WebGPURenderer.info.render));
  fs.mkdirSync(path.join(here, 'tip/yuzey'), { recursive: true }); fs.writeFileSync(path.join(here, 'tip/yuzey/uretilen.ts'), text); tsc('.');
});

test('three.js için yazılmış TypeScript kodu ve eklenti tipleri derlenir', () => tsc('eklenti'));

test('index.d.ts, index.js ile aynı modülleri dışa verir', () => { const lines = f => fs.readFileSync(path.join(here, '..', f), 'utf8').split('\n').slice(1).filter(l => /^export .*from/.test(l)); assert.deepEqual(lines('index.d.ts'), lines('index.js')); });
