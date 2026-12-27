// three.js'in çizimle ilgisi olmayan sınıflarını (matematik, geometri, doku tanımı, yükleyici tabanı) değiştirmeden js/three altına kopyalar.
// Kullanım: node js/vendor.mjs [three klasörü]. Object3D ve malzeme bizimki; aynı adlı dosyalar src/'yi dışa verir.
import fs from 'node:fs'; import path from 'node:path';
const here = import.meta.dirname, three = path.resolve(process.argv[2] ?? path.join(here, '../bench/web/node_modules/three')), out = path.join(here, 'three');
const roots = ['constants.js', 'utils.js', 'geometries/Geometries.js', 'extras/Controls.js', 'extras/DataUtils.js', 'core/ThreeObject3D.js', 'objects/Mesh.js', 'objects/SkinnedMesh.js', 'objects/Skeleton.js', 'math/Interpolant.js',
  ...['AnimationMixer', 'AnimationAction', 'AnimationClip', 'AnimationUtils', 'AnimationObjectGroup', 'KeyframeTrack', 'PropertyBinding'].map(n => `animation/${n}.js`),
  ...['Vector2', 'Vector3', 'Vector4', 'Quaternion', 'Euler', 'Matrix3', 'Matrix4', 'Color', 'ColorManagement', 'MathUtils', 'Spherical', 'Cylindrical', 'Ray', 'Plane', 'Box2', 'Box3', 'Sphere', 'Triangle', 'Line3', 'Frustum'].map(n => `math/${n}.js`),
  ...['EventDispatcher', 'BufferAttribute', 'BufferGeometry', 'InterleavedBuffer', 'InterleavedBufferAttribute', 'InstancedBufferAttribute', 'Layers', 'Raycaster', 'Timer'].map(n => `core/${n}.js`),
  ...['Texture', 'DataTexture', 'CanvasTexture'].map(n => `textures/${n}.js`), ...['Loader', 'FileLoader', 'LoadingManager', 'DataTextureLoader'].map(n => `loaders/${n}.js`)];
const own = { 'core/Object3D.js': "export { Object3D } from '../../src/node.js';\n", 'objects/Bone.js': "export { Bone } from '../../src/skinning.js';\n", 'materials/MeshBasicMaterial.js': "export { MeshBasicMaterial } from '../../src/materials.js';\n" };
const from = { 'core/ThreeObject3D.js': 'core/Object3D.js' };   // özgün sınıf; src/node.js yalnız metotlarını ödünç alır
const seen = new Set(), todo = [...roots]; fs.rmSync(out, { recursive: true, force: true });
while (todo.length) {
  const f = todo.pop(); if (seen.has(f)) continue; seen.add(f);
  const text = own[f] ?? fs.readFileSync(path.join(three, 'src', from[f] ?? f), 'utf8'), to = path.join(out, f);
  fs.mkdirSync(path.dirname(to), { recursive: true }); fs.writeFileSync(to, text);
  if (!own[f]) for (const [, dep] of text.matchAll(/^(?:import|export)[^;]*?from\s+'(\.[^']+)'/gm)) todo.push(path.join(path.dirname(f), dep));
}
fs.copyFileSync(path.join(three, 'LICENSE'), path.join(out, 'LICENSE'));
const { version } = JSON.parse(fs.readFileSync(path.join(three, 'package.json'), 'utf8')); fs.writeFileSync(path.join(out, 'VERSION'), version + '\n');
console.log(`three ${version}: ${seen.size} dosya`);
