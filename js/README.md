# rustgen

three.js r188's class names and behaviour; the drawing is done in Rust (wasm + WebGPU). Change the import, keep your scene code. TypeScript types are included. Needs a browser with WebGPU; there is no WebGL fallback.

With many objects it is several times faster than three.js: 50,000 separately spinning meshes take 11 ms per frame on screen instead of 69–71 ms, 500 animated characters 5.2–5.7 ms instead of 30–34 ms (RTX 4060 Laptop, three.js WebGL). With a handful of objects three.js WebGL is faster. All measurements and the source: [github.com/f23783/rustgen](https://github.com/f23783/rustgen).

```sh
npm install rustgen
```

The line that changes in existing code:

```js
import * as THREE from 'rustgen';           // before: from 'three/webgpu'
const renderer = new THREE.WebGPURenderer();
await renderer.init();                       // same as in three.js; setAnimationLoop does it by itself
```

You do not need a bundler: the package is plain ES modules, so it is enough to point an import map at `index.js` and serve the folder. The wasm file (650 KB gzipped) downloads by itself on import.

## three.js addons, TypeScript and bundlers
Unmodified addons work if the name `three` resolves to rustgen; `OrbitControls`, `BufferGeometryUtils` and `SkeletonUtils` have been tried. For this, install `three` as well and redirect only the exact name `three`:

```js
// vite.config.js
export default {
  resolve: { alias: [{ find: /^three$/, replacement: 'rustgen' }] },   // webpack: alias: { three$: 'rustgen' }
  optimizeDeps: { exclude: ['rustgen', 'three'] },                      // needed in Vite 7 and earlier
  build: { target: 'es2022' },                                          // needed in Vite 6 and earlier
};
```

The types are inside the package. Those of the classes copied from three.js come from `@types/three`; an unsupported class does not compile, and a property without effect is struck through in the editor. For the addons' types install `@types/three` and add `"paths": { "three": ["./node_modules/rustgen"] }` to `tsconfig.json`.

Tried with: Vite 6, 7 and 8, webpack 5, an import map without a bundler, TypeScript 5.9 and 7.1. esbuild alone does not carry the wasm file along: copy `pkg/rustgen_web_bg.wasm` into a `pkg/` folder one level above the output, or use `--external:rustgen`. In Node, importing and building a scene work; drawing needs a browser.

## What is there
- **Scene:** `Object3D`, `Group`, `Mesh`, `Scene` (colour or HDR background, environment map), `PerspectiveCamera`, `AmbientLight`, `DirectionalLight`, `PointLight`, shadows, layers.
- **Materials:** `MeshStandardMaterial`, `MeshBasicMaterial`; `map`, `normalMap`, `roughnessMap`, `metalnessMap`, `aoMap`, `emissiveMap`, `alphaTest`, `transparent`, vertex colours.
- **Animation:** `AnimationMixer`, `AnimationAction`, `AnimationClip`, all track types, `AnimationUtils`, `SkinnedMesh`, `Skeleton`, `Bone`. `SkeletonUtils.clone` works unmodified.
- **Morph:** `morphAttributes` (position, normal, colour; relative or absolute), `morphTargetInfluences`, `morphTargetDictionary`, `updateMorphTargets`, glTF targets with their default weights, names and weight tracks. There is no limit on the number of targets; it works together with skeletons, shadows, masking and transparency.
- **Loaders:** `GLTFLoader`, `TextureLoader`, `HDRLoader`; these are rustgen's own, do not take them from `three/addons`.
- **Copied unchanged from three.js (MIT, `three/`):** all maths classes, all built-in geometries, `BufferGeometry`, curves, `Raycaster`, textures, `FileLoader`, `Controls`.

## What to know about speed
- The JS cost of a frame grows with the number of objects that **changed**, not with the total. `matrixAutoUpdate = false`, merging by hand and `BatchedMesh` are not needed.
- Share geometries and materials; meshes written one by one are gathered into a single draw automatically.
- Remove many objects in one call: `scene.remove(...list)`. Removing them one by one shifts the large `children` array every time, as in three.js.
- An animated bone's value stays in wasm; reading `bone.position` fetches it. Reading every bone every frame gives this gain back.
- `morphTargetInfluences` is a plain array as in three.js: write to it whenever you like, no extra call is needed. It costs one comparison per weight per frame. A target whose weight is zero, or that does not move a vertex, costs nothing on the GPU.
- Adding, removing or hiding an object uploads the whole scene to the GPU again (3.4 MB with 50,000 objects). Changing a geometry's contents uploads all geometries again; do not do it every frame.

## Differences from three.js
- Writing a non-default value to a property without effect logs a warning to the console, once.
- Fields such as `position` and `color` track changes themselves. `updateMatrixWorld()` and `updateProjectionMatrix()` exist but are not needed; materials do not need `needsUpdate` either. Textures and geometry attributes do need `needsUpdate = true`.
- `matrixAutoUpdate = false` works as in three.js (after writing to `matrix`, call `updateMatrixWorld()` or set `matrixWorldNeedsUpdate = true`), but shear is not kept.
- If a glTF morph target has no `POSITION` or `NORMAL`, the offset is zero (the glTF rule); three.js puts the base attribute there and adds it a second time.
- The meshes of two nodes that use the same glTF mesh get different names. three.js gives both the same name and applies the weight track to the first.
- A single-target track such as `morphTargetInfluences[name]` is applied after a track that writes the same mesh's whole array; in three.js the order is the order in which the actions started.
- Two trees drawn at the same time cannot share objects; only a top-level object can be drawn.
- The canvas is always opaque; `scene.background = null` is black.
- Transparent surfaces do not write depth (like `depthWrite: false`).
- `SkinnedMesh.bindMode` can only be `AttachedBindMode` (the glTF rule). Bones must be in the scene.
- `dispose()` releases the GPU copy when the last object using it is gone. Environment maps live as long as the scene.
- Not there: `InstancedMesh` and `BatchedMesh` (not needed), `BackSide`, multiple materials, lines, points, `Sprite`, `SkeletonHelper`, `SpotLight`, `HemisphereLight`, `OrthographicCamera`, `RenderTarget`, fog, antialiasing, node materials (TSL), a WebGL fallback.

## Development
`js/build.sh` builds the wasm. `node js/vendor.mjs` refreshes the copied three.js files and types. `(cd js && npm test)` compares the wasm scene with the real three.js and the types with the running API (first `(cd bench/web && npm ci)` and `(cd js && npm ci)`). Example page: serve `js/` and open `ornek/`. Pixel parity: `bench/eslik.sh`.
