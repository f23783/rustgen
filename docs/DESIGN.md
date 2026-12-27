# rustgen: design

Offers three.js's scene model (Scene, Mesh, Material, Camera) in Rust, on a GPU-driven renderer.
WebGPU in the browser (wasm), Vulkan/Metal/DX12 on the desktop.

## Why it should be fast
Every frame, three.js does separate work for each object: composing the matrix, testing visibility, sorting, uploading uniforms, issuing the draw call.
The cost grows with the number of objects. In rustgen:
1. The scene lives in flat arrays, with parents before children. Only a dirty node and what is below it are recomputed (`Lean: World.pass_cost`).
2. World matrices stay on the GPU; only the ranges that changed are uploaded.
3. Visibility testing runs in a compute shader; the GPU writes each group's instance count.
4. Material values sit in one buffer, so a different colour needs no separate draw. Number of draws = number of distinct (shading, side, geometry) combinations.
5. The user does not write InstancedMesh by hand; separate meshes are merged automatically.

## Textures (v0.2)
Textures of the same size are collected in the pages of a `texture_2d_array`; the layer number is in the material buffer. Materials with different textures are therefore drawn in the same group. No bindless support is needed in the browser.
Opaque draws are recorded once into a `RenderBundle`; the CPU cost per frame does not depend on the number of geometries. Transparent objects are sorted back to front on the CPU.

## Clustered drawing (v0.4)
In the browser the bottleneck is the number of draw commands: ~0.17 µs per command, 2000 geometries × 7 views = 14,000 commands (`bench/deney/RAPOR.md`, in Turkish).
- Groups with instances × triangles ≤ 1000 are split into clusters (≤128 triangles, ≤256 vertices) when there are at least 200 such groups. The rest stay on the instanced path.
- For every view a compute shader tests the clusters and writes to a shared index buffer: `item << 8 | vertex`. One draw per class (variant + texture set); the vertex shader reads the node and the vertex from storage.
- Each cluster's place in the index buffer is **fixed**, and a culled cluster writes empty triangles. Atomic allocation drew fewer triangles, but it made pixels at equal depth change from frame to frame.
- `Renderer::set_clustering(Never | Always)` is for experiments and debugging.

## Environment map (v0.5)
- three.js r188's PMREM method: equirectangular → cube → mips filtered by roughness. On the GPU, once, when the map is first used.
- Shadow and environment are two independent bits; of the four shader variants only those in use are compiled. Without an environment there is neither a binding nor a read.
- The background is drawn after the opaque objects, on the far plane, so covered pixels cost nothing. The direction is computed as on three.js's sphere.
- Two filtered maps are kept; a third evicts the oldest.

## Tone mapping (v0.6)
- three.js r188's six curves (`frame.wgsl`). three.js WebGPU always draws the scene to an intermediate texture and converts it in a screen pass. In an opaque frame rustgen applies the curve in the fragment shader, with no intermediate texture and no pass.
- With transparent surfaces, blending has to happen in linear light; in such a frame the screen pass that already exists applies the curve.
- The curve and the exposure are uniforms and create no variants: changing them causes neither compilation nor re-recording.
- The background colour is a clear value and does not go through a shader; `ToneMapping::apply` applies the same curve on the CPU. `tests/tone.rs` checks that the two copies agree, and the pixel table in `tone.rs` checks them against three.js.
- Light is clamped to the largest f16 value; infinity would produce NaN (a black dot) in the curves.

## JavaScript API (v0.7)
- The scene tree is plain JS (`js/src/node.js`), and the scene in wasm is its copy. The only gateway is `js/src/bridge.js`: writes go into dirty lists, and `render` transfers them in bulk through a shared staging memory. There is no wasm call per object, and unchanged objects are not visited.
- Transforms are kept not in object fields but in `Float64Array` chunks of 256 nodes. In V8 every floating-point field is a separate box; the chunks made both setup and writes ~1.7 times faster. A chunk is garbage collected when the last node in it is, so nothing has to be released by hand.
- Whichever of `rotation` and `quaternion` was written last is authoritative, and the other is not computed until it is read. The Euler → quaternion conversion is in Rust, with four-wide SIMD.
- Tree changes are reconciled against the final state: add → reparent → remove. An object removed and added back in the same frame transfers nothing. In the core each of the three is a single pass (`LeanAlgo/Batch.lean`, `.lean-algo/results/toplu.md`).
- Resources (geometry, material, texture) are counted per scene; `dispose` returns the number when the last user is gone. A resource holds the scene weakly, so a shared material does not keep an abandoned scene in memory.
- A broken resource (an array of the wrong length, a malformed texture) does not cut the transfer short: its place stays empty and the error is thrown at the end of the frame.
- three.js classes that have nothing to do with drawing are copied unchanged (`js/vendor.mjs`): their behaviour is the same by definition, and three.js addons work.

## Animation and skinning (v0.8)
- **Sampling** (`rustgen-core/src/animation.rs`): channels that share a time array form a group; there is one search, and the values lie in contiguous rows per key. The cursor walks forward, and a whole playback takes at most as many steps as there are keys (`LeanAlgo/Anim.lean: play_linear`). The blending order and formulas are those of three.js's `PropertyMixer`.
- **Timing** is three.js's own `AnimationMixer`/`AnimationAction` code; only the track evaluation moves to Rust. Tracks that Rust does not cover (material, visibility, smooth curve) stay on the JS path.
- **Bone values are not copied to JS.** The mixer's evaluation number goes up; when a bone's `position` or `matrixWorld` is read, only that node is fetched. An animation at rest does not overwrite what was written by hand, as in three.js.
- **The palette is on the GPU:** the world matrices are already there, so `world × inverse bind` is multiplied in a compute shader. The vertex shader blends four bones and uses the result in place of the node's world matrix. All copies of the same geometry are one instanced draw.
- **The visibility sphere** is computed from the pose every frame: each bone's bind sphere is moved and their boxes are merged (`blend_in_range`: a weighted average cannot leave the range). three.js computes the sphere once, in the first pose.

## Morph targets (v0.9)
- **Compact storage** (`rustgen-core/src/morph.rs`): a bitmap per vertex says which targets move it, and only the non-zero offsets are stored. An offset's place is the number of bits before it in the bitmap.
- **The vertex shader** intersects this bitmap with the mesh's "weight is not zero" bitmap and reads only the offsets in the intersection: `5 + 3⌈T/32⌉ + (1+s)·|active ∩ moving the vertex|` words per vertex (s: 3 for position, 6 with normals, 10 with colour). three.js reads all weights and every active target at every vertex. Proof in `LeanAlgo/Morph.lean`: the result is the same, from 8 targets up no input needs more reads (below that at most 7 extra words), and every offset read is needed.
- **Precomputing in a compute shader** was rejected: it needs a separate vertex buffer per copy, splits the instanced draw, and also computes copies that are off screen.
- Absolute targets are converted to offsets while loading; the order of addition is three.js's.
- **Visibility:** the sphere grows by `Σ|weight| · the target's largest offset` (`displaced_within`). three.js builds the sphere independently of the weights; with a weight above 1 a mesh can disappear too early.
- **Weights** are sampled in animations as bindings of four (`Channel::Weights`), then written to the mesh's plain JS array. Unlike bones they are not left in wasm, so that code holding a reference to the array (such as a UI slider) does not see a stale value. The weights of a changed mesh go to the GPU; the `RenderBundle` is not recorded again.

## npm package and types (v0.10)
- The package is unbundled ES modules; the only binary file is the wasm, found with `new URL(..., import.meta.url)`. Vite 8 and webpack 5 carry it along by themselves; where a bundler does not, the error says what to do.
- The types of the copied three.js files are the files at the same path in `@types/three` (`vendor.mjs`). `@types/three` is not a dependency: its `Object3D` requires members that ours does not have. The types of our own classes are written by hand in `src/*.d.ts`.
- `test/tipler.test.js` compares the types with the running API: members in both directions with `keyof`, default values one by one. The test fails until a new member is written into the types.
- Properties without effect stay in the types as `@deprecated`: existing code compiles, and the editor strikes them through.
- Source paths in the wasm do not reveal the machine that built it (`--remap-path-prefix`); the licences of the Rust libraries inside are in `pkg/THIRD-PARTY.txt`.

## Limits
See the list in the README. On the instanced path the order of instances of the same geometry is atomic: opaque instances of the same geometry that coincide exactly can flicker. On the clustered path the order is fixed.

## Shadows
- A shadow map goes through the same path as a second camera would: culling on the GPU → indirect draw → recorded `RenderBundle`. The grouping key is only (side, mask texture, geometry); colours do not split the shadow.
- All views share one index buffer in slices (`LeanAlgo/Shadow.lean`: the slices are disjoint, writes stay inside the buffer, culling cost = dirty views × nodes).
- The map is redrawn only when the world, the structure, a material that affects the shadow, or a light matrix changes. A single moving node makes all views dirty.
- Directional lights use `texture_depth_2d_array`, point lights `texture_depth_cube_array`.
