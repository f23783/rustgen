// three.js'in çizimle ilgisi olmayan sınıflarını (matematik, geometri, doku tanımı, yükleyici tabanı) değiştirmeden js/three altına kopyalar.
// Tipler @types/three'nin aynı yerdeki dosyalarıdır; index.d.ts, index.js'ten üretilir.
// Kullanım: node js/vendor.mjs [three klasörü] [@types/three klasörü]. Object3D ve malzeme bizimki; aynı adlı dosyalar src/'yi dışa verir.
import fs from 'node:fs'; import path from 'node:path';
const here = import.meta.dirname, three = path.resolve(process.argv[2] ?? path.join(here, '../bench/web/node_modules/three')), types = path.resolve(process.argv[3] ?? path.join(here, 'node_modules/@types/three')), out = path.join(here, 'three');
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

// --- Tipler ---
const src = (name, ...names) => `export { ${names.join(', ')} } from '../../src/${name}.js';\n`, none = (...names) => names.map(n => `/** rustgen'de yok. */\nexport type ${n} = never;\n`).join('');
const ownTypes = {
  'core/Object3D': src('node', 'Object3D', 'Object3DEventMap'), 'core/ThreeObject3D': src('node', 'Object3D'), 'extras/lib/earcut': "export default function earcut(data: ArrayLike<number>, holeIndices?: ArrayLike<number> | null, dim?: number): number[];\n",
  'objects/Mesh': src('objects', 'Mesh'), 'objects/SkinnedMesh': src('skinning', 'SkinnedMesh'), 'objects/Skeleton': src('skinning', 'Skeleton', 'SkeletonJSON'), 'objects/Bone': src('skinning', 'Bone'),
  'materials/MeshBasicMaterial': src('materials', 'MeshBasicMaterial'), 'materials/Material': src('materials', 'Material'), 'cameras/Camera': src('objects', 'Camera'),
  'core/GLBufferAttribute': none('GLBufferAttribute'), 'core/RenderTarget': none('RenderTarget'), 'objects/Sprite': none('Sprite'), 'textures/CompressedTexture': none('CompressedTexture', 'CompressedTextureMipmap'), 'textures/CubeTexture': none('CubeTexture'),
  'renderers/webxr/WebXRController': none('XRTargetRaySpace'), 'renderers/common/IndirectStorageBufferAttribute': none('IndirectStorageBufferAttribute') + 'export default IndirectStorageBufferAttribute;\n',
};
const typed = new Set(), names = [...seen].map(f => f.slice(0, -3));
while (names.length) {
  const f = names.pop(); if (typed.has(f)) continue; typed.add(f); const text = ownTypes[f] ?? fs.readFileSync(path.join(types, 'src', f + '.d.ts'), 'utf8'), to = path.join(out, f + '.d.ts');
  fs.mkdirSync(path.dirname(to), { recursive: true }); fs.writeFileSync(to, text);
  if (!ownTypes[f]) for (const [, dep] of text.matchAll(/(?:from|import\()\s*["'](\.[^"']+)\.js["']/g)) names.push(path.join(path.dirname(f), dep));
}
fs.copyFileSync(path.join(types, 'LICENSE'), path.join(out, 'LICENSE-types'));
fs.writeFileSync(path.join(here, 'index.d.ts'), fs.readFileSync(path.join(here, 'index.js'), 'utf8').replace(/^\/\/.*\n/, "// Generated from index.js (vendor.mjs).\n").replace(/REVISION = '\d+'/, 'REVISION: string'));

fs.copyFileSync(path.join(three, 'LICENSE'), path.join(out, 'LICENSE'));
const { version } = JSON.parse(fs.readFileSync(path.join(three, 'package.json'), 'utf8')); fs.writeFileSync(path.join(out, 'VERSION'), version + '\n');
console.log(`three ${version}: ${seen.size} dosya, ${typed.size} tip dosyası`);
