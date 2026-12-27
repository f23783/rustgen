# rustgen

[Türkçe](README.tr.md)

three.js's scene model (Scene, Mesh, Material, Camera) on a GPU-driven renderer written in Rust. WebGPU in the browser (wasm, 650 KB gzipped, glTF reader included), Vulkan/Metal/DX12 on the desktop.
You add separate meshes; batching, visibility testing and uploading are the engine's job.
**From JavaScript** it uses three.js's names, and in most scenes only the `import` line changes: [js/README.md](js/README.md).
On npm: [`npm install rustgen`](https://www.npmjs.com/package/rustgen) (TypeScript types included).

```js
import * as THREE from 'rustgen';
const renderer = new THREE.WebGPURenderer(); await renderer.init();
const mesh = new THREE.Mesh(new THREE.TorusKnotGeometry(), new THREE.MeshStandardMaterial({ color: 'teal' })); scene.add(mesh);
renderer.setAnimationLoop(t => { mesh.rotation.y = t / 1000; renderer.render(scene, camera); });
```

## How much faster than three.js?
It depends on how many objects the scene has. Time until the frame is on screen, in ms, on an RTX 4060 Laptop; in parentheses, how many times rustgen's time that is (above 1×, rustgen is faster):

| Scene | rustgen | three.js, plain WebGL meshes | three.js, best hand tuning |
|---|---|---|---|
| 50,000 separate meshes spinning | **11** | 69–71 (6.3–6.5×) | 59 (5.4×) |
| 500 animated characters | **5.2–5.7** | 30–34 (5.3–6.5×) | – |
| 500 faces with 52 morph targets | **2.2–2.7** | 24 (8.9–10.9×) | 8.5 (3.1–3.9×) |
| 2000 different geometries spinning | 1.9–2.2 | 8.2–8.4 (3.7–4.4×) | **1.3–1.4** (0.6–0.7×) |
| 10 animated characters | 1.8–2.0 | **1.1–1.2** (0.6–0.7×) | – |
| a single model, static | 1.8–2.1 | **0.8** (0.4×) | – |

**With many objects it is several times faster; with a handful of objects it is slower,** because presenting a WebGPU canvas costs ~2 ms by itself. Except for the single model, both sides run the same JavaScript code. Conditions, WebGPU columns and engine-only times are below.

## Measurements (v0.4, 2026-12-26)
RTX 4060 Laptop, Ryzen 7 7435HS, Chromium 159, three.js r188, 1280×720, PBR materials. Frame time in ms, lower is better. Each cell: **engine / presented**.
- **engine:** without canvas swaps, at most 8 frames in flight. The speed of the engine alone.
- **presented:** canvas on the page, driven by `requestAnimationFrame`, vsync off (Xvfb). The closest to what a user sees.
- **best hand tuning:** the fastest three.js `BatchedMesh` variant measured in that scene; it was WebGL every time.

### Many objects: 4 geometries, 8 materials
| Scene | rustgen | three.js best hand tuning | three.js WebGL mesh | three.js WebGPU mesh |
|---|---|---|---|---|
| 50,000 spinning | **2.9–3.3 / 10–11** | 18–19 / 60–67 | 67 / 69 | 194 / 201 |
| 50,000 spinning, sun shadow | **2.9–3.3 / 13–14** | 24–25 / 68–74 | 136 / 143 | 517 / 571 |
| 50,000, only the camera moves | **0.65 / 2.5** | 4.1 / 9.3 | – | – |
| 50,000, only the camera moves, sun shadow | **0.77 / 2.3** | 4.0 / 9.6 | – | – |
| 10,000 spinning, point light shadow (6 faces) | **0.85 / 3.0–3.5** | 8.5–9.5 / 25–26 | 36 / 62 | 108 / 122 |

### Many geometries: 2000 different geometries, 8 textured materials
| Scene | rustgen | rustgen v0.3 | three.js best hand tuning | three.js WebGL mesh | three.js WebGPU mesh |
|---|---|---|---|---|---|
| spinning | **0.41** / 2.2 | 0.46 / 2.6–2.8 | 0.62–0.75 / **1.5** | 5.5 / 8.7 | 13 / 15 |
| spinning, sun shadow | **0.76** / 2.2–2.6 | 0.87 / 3.2–3.8 | 1.05 / 2.3 | 11 / 27 | 30 / 32 |
| spinning, point light shadow | **1.1 / 2.4–2.6** | 2.8 / 5.8 | 1.8 / 3.4–3.6 | 19 / 51 | 43 / 49 |
| only the camera moves | 0.40 / 2.0 | 0.39 / 2.3 | **0.29 / 1.2** | – | – |

### Environment map (v0.5)
The same scenes, with a 1024×512 HDR map both lighting the scene and showing in the background. It is filtered once; after that it costs two cube reads per pixel.

| Scene | rustgen, no map | rustgen, with map | three.js best hand tuning, with map | three.js WebGL mesh | three.js WebGPU mesh |
|---|---|---|---|---|---|
| 50,000 spinning | 2.6–2.7 / 9–10 | **2.7–2.8 / 9.2–9.5** | 16–17 / 50–55 | 66 / 74 | 171 / 186 |
| 2000 different geometries spinning | 0.38 / 1.7 | **0.45** / 1.6–1.7 | 0.54–0.55 / **1.2** | 5.3 / 11 | 13 / 14 |
| 28 metal spheres, static | – | **0.11** / 1.7 | – | 0.17 / **0.9** | 0.26 / 1.5 |

### Tone mapping (v0.6)
The curve needs no separate screen pass: in an opaque frame it is applied directly in the fragment shader. Its cost is within measurement noise. With ACES on:

| Scene | rustgen, off | rustgen, ACES | three.js best hand tuning, ACES | three.js WebGPU mesh, ACES |
|---|---|---|---|---|
| 50,000 spinning | 2.7–2.8 / 9.2–10.5 | **2.6–2.8 / 9.4–9.7** | 20–22 / 55–56 | 162 / 174 |
| 2000 different geometries spinning, with environment map | 0.46–0.49 / 1.8–2.0 | **0.48–0.50** / 1.7–2.1 | 0.54–0.78 / **1.2–1.8** | – |

### JavaScript API (v0.7)
The three.js benchmark page as it is, with only the module swapped: the animation loop and the scene setup are the same JavaScript code. 50,000 separate objects:

| Scene | rustgen, from JS | rustgen, from Rust | three.js best hand tuning | three.js WebGL mesh | three.js WebGPU mesh |
|---|---|---|---|---|---|
| spinning | **5.3–5.5 / 11** | 2.8 / 10 | 22 / 59 | 58–60 / 69–71 | 175–182 / 197–202 |
| spinning, sun shadow | **6.2–6.3 / 13–14** | – | 24 / 67 | – | – |
| only the camera moves | **0.63 / 1.8–1.9** | 0.68 / 2.2 | – | – | – |
| 200 objects removed and 200 added every frame | **3.2 / 12–13** | – | – | 60–65 / 67–68 | – |
| 2000 different geometries spinning | **0.41** / 1.9–2.2 | 0.41 / 2.0 | 0.62–0.66 / **1.3–1.4** | 5.3–5.6 / 8.2–8.4 | – |

Driving from JS costs only per moving object, ~50 ns: the write, the transfer, Euler → quaternion. In v0.8, measured alternately on the same machine: spinning 5.5–5.7 (v0.7: 5.5), 200 added/removed 3.5 (v0.7: 3.3), camera only unchanged.

![10,000 separate meshes driven from JavaScript](docs/gorsel/js.png)

### Animation and skinning (v0.8)
500 characters, each with its own skeleton (42 bones), its own `AnimationMixer` and its own speed; 9,000 vertices, two materials. The code is the same JavaScript on both engines: `GLTFLoader`, `SkeletonUtils.clone`, `mixer.update`.

| Scene | rustgen, from JS | three.js WebGL | three.js WebGPU |
|---|---|---|---|
| 500 characters playing | **2.1–2.2 / 5.2–5.7** | 26–32 / 30–34 | 32–35 / 34–37 |
| playing, sun shadow | **3.2–3.3 / 6.5** | 31–35 / 58–59 | 41–48 / 45–55 |
| bones at rest, only the camera moves | **2.0 / 2.2–2.3** | 20–21 / 29–31 | 31 / 34 |
| 10 characters playing | **0.13** / 1.8–2.0 | 0.30–0.37 / **1.1–1.2** | 0.53 / 1.8 |

Two rounds, the second in reverse order (`bench/results/v08-temiz.jsonl`); WebGPU cells with a single value are a single run. `v08-animasyon.jsonl` was recorded while a game was running on the same GPU; its times are 1.2–2.9 times longer.

In rustgen the whole scene is three draw commands. three.js's `BatchedMesh` and `InstancedMesh` do not support skeletons, so there is no hand-tuned column.

![25 characters in one scene: three clips, sun shadow, HDR background, ACES](docs/gorsel/karakter.png)

### Morph targets (v0.9)
500 faces with 52 targets, each with its own `AnimationMixer`: 6,000 vertices, 12 targets active at a time on average, a vertex moved by 7 targets on average.

| Scene | rustgen, from JS | three.js hand-tuned | three.js WebGPU mesh | three.js WebGL mesh |
|---|---|---|---|---|
| 500 faces playing | **1.5–1.6 / 2.2–2.7** | 7.2 / 8.5 | 8.1–8.2 / 11 | 7.7–7.8 / 24 |
| playing, sun shadow | **2.8–2.9 / 3.4** | 11 / 13 | 13–14 / 18–19 | 17 / 47 |
| weights at rest, only the camera moves | **1.5 / 1.8** | – | 6.8–7.0 / 7.8–8.2 | 7.7–7.8 / 24–25 |
| 10 faces playing | **0.11–0.12** / 1.6–1.8 | – | 0.23–0.24 / 1.4–1.5 | 0.21 / **0.86–0.93** |

Hand-tuned: `InstancedMesh.setMorphAt` on WebGPU (12 / 14 on WebGL). Two rounds, the second in reverse order (`bench/results/v09-morph.jsonl`).
The gain is on the GPU: a vertex reads only the targets that are both active and actually move it. The model is generated (`bench/models/uret.py`); with a model where every target moves every vertex the gap shrinks. Scenes without morph targets run as fast as in v0.8.

![Morph: relative, absolute, coloured, transparent, masked and skinned meshes](docs/gorsel/morph.png)

### A real model: DamagedHelmet
Khronos's sample model (one object, 15,000 triangles, 5 JPEG textures), with a sun shadow and an HDR map. From five angles the image matches three.js WebGPU (mean difference ≤ 0.013/255), with no warnings.

| | rustgen | three.js WebGL | three.js WebGPU |
|---|---|---|---|
| static | 0.12 / 1.8–2.1 | **0.12 / 0.8** | 0.21–0.22 / 1.6 |
| until the first frame | 530–610 ms | 420–510 ms | 430–590 ms |

**rustgen gains nothing with a single object:** WebGL is ahead on screen, and startup is no faster either. rustgen's advantage appears as the number of objects grows.
The model is not in the repository (CC BY 4.0 and CC BY-NC 4.0): put `DamagedHelmet.glb` from [glTF-Sample-Assets](https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/DamagedHelmet) into `bench/models/`, then run `node run.mjs rustgen:static:@DamagedHelmet:gunes:arka webgpu:static:@DamagedHelmet:gunes:arka --hizli --an=5 --shot=/tmp/x`.

**In a small scene without shadows, hand-tuned WebGL gets the frame on screen sooner.** Presenting a WebGPU canvas in the browser takes ~2 ms by itself; in WebGL it takes ~1 ms. rustgen's own share of that is 0.4 ms.

When reading the tables:
- In the v0.4–v0.6 tables rustgen's animation loop is in Rust while three.js's is in JavaScript. The v0.7 table has the measurement with the same JavaScript code.
- With 50,000 spinning objects, presenting takes ~3 times as long as the engine alone, on both sides. I did not find the cause; it may be specific to this machine or to Xvfb.
- One machine, one browser, 1–2 runs; other applications were open while measuring.
- Times given for v0.1–v0.3 were measured under a different rule and cannot be compared with these tables. The three.js WebGPU shadow times in `bench/results/v03-*` may include incomplete drawing (`bench/deney/RAPOR.md`, in Turkish).

**The image** matches three.js WebGPU: in 28 test scenes at most 0.03% of the pixels differ by more than 2/255 (500 characters). The mean difference is ≤ 0.061/255 in 26 scenes; it is 0.55 and 0.61 in two stages of the API page, a 1/255 rounding difference in the background. The six tone curves are ≤ 0.003/255 in three scenes.

![Metal spheres drawn with rustgen](docs/gorsel/metal.png)

Parity: `bench/eslik.sh` draws 22 scenes with the JavaScript API and with three.js WebGPU and compares them.
Repeat: `bench/web/build.sh && cd bench/web && node run.mjs rustgen:dynamic:50000 webgl-nosort-batched:dynamic:50000`

## Setup
You need Rust 1.100.1 (the version tested) and Node 22+. For measurements and images also chromium, Xvfb and a GPU with WebGPU support.
The test models need Python 3, numpy and Pillow.

```sh
rustup target add wasm32-unknown-unknown
# the version must match wasm-bindgen in Cargo.lock
cargo install wasm-bindgen-cli --version 0.2.131 --locked
cargo test -p rustgen-core -p rustgen-gltf
cargo test -p rustgen-render                  # needs a Vulkan/Metal/DX12 device
bench/web/build.sh                            # wasm: js/pkg and bench/web/pkg; offline: RUSTGEN_OFFLINE=1
(cd bench/web && npm ci) && (cd js && npm ci && npm test)
python3 -I bench/models/uret.py 500 2000      # test models
(cd bench/web && node run.mjs rustgen:dynamic:50000 webgl-nosort-batched:dynamic:50000)
```
Code comments, internal reports and the benchmark's scene names are in Turkish (`gunes` sun, `nokta` point light, `ikisi` both, `arka` background).

## Shadows
```rust
let sun = Vec3::new(3., 5., 2.);
scene.lights.push(Light::Directional { color: Vec3::ONE, intensity: 2.5, direction: sun,
    shadow: Some(Shadow { map_size: 2048, ..Shadow::around(Vec3::ZERO, 10., sun) }) });
scene.set_shadow(mesh, true, true)?;   // cast, receive; both start off, as in three.js
```
Directional and point lights, with three.js's default PCF filter. All point lights use the largest `map_size`. Compare: `node run.mjs rustgen:static:@golge:ikisi webgpu:static:@golge:ikisi --hizli --shot=/tmp/x`.

## Environment map
```rust
let map = scene.add_environment(EnvironmentMap::from_hdr(&std::fs::read("sky.hdr")?)?);
scene.environment = Some(Environment::new(map));                                  // lights the scene
scene.backdrop = Some(Backdrop { blurriness: 0.3, ..Backdrop::new(map) });        // shows in the background
```
A Radiance `.hdr` (RGBE) file, or a map generated with `EnvironmentMap::from_fn`. Intensity and rotation change without filtering again. A map whose side exceeds the device's texture limit (8192 in most places) is averaged down. A sharp background keeps a cube with sides as long as the map's height, as in three.js: 50 MB at 2048×1024, 805 MB at 8192×4096. Compare: `node run.mjs rustgen:static:@metal::arka webgpu:static:@metal::arka --hizli --shot=/tmp/x`.

## Tone mapping
```rust
renderer.tone_mapping = ToneMapping::AcesFilmic;   // None, Linear, Reinhard, Cineon, AcesFilmic, AgX, Neutral
renderer.exposure = 1.2;
```
Bright areas are compressed smoothly instead of being clipped to white. Off by default, as in three.js; while it is off, exposure is not applied either. Both can change freely every frame, and nothing is recompiled. As in three.js's `WebGPURenderer` it applies to the whole image, background colour and sky included; there is no equivalent of `material.toneMapped`. Compare: `node run.mjs rustgen:static:@ton:::aces webgpu:static:@ton:::aces --hizli --shot=/tmp/x`.

![The same scene: off, ACES, AgX, Neutral](docs/gorsel/ton.png)

## Animation
```rust
let document = rustgen_gltf::Document::parse(&bytes, &mut |_| None)?;              // then `instantiate`; the skeleton is bound automatically
let clip = Arc::new(Clip::new(&document.animations()[0].tracks)?);
let mut mixer = Mixer::new();
let bindings = clip.channels().iter().map(|&(node, channel)| mixer.bind(node, channel)).collect();
let walk = mixer.add_action(clip, bindings);                                       // enable the bindings with `set_live`
mixer.evaluate(&[Layer { action: walk, time, weight: 1.0, additive: false }]);     // several layers blend
mixer.apply(&mut scene, since, |node| loaded.nodes[node as usize]);
```
Linear, step and glTF cubic tracks. In Rust, looping, transitions and events are left to the caller; in JavaScript three.js's `AnimationMixer` provides all of them.

## glTF
`rustgen_gltf::load_file("model.glb", &mut scene)`. GLB and JSON, PNG/JPEG, the five PBR maps, masking and transparency, vertex colours, skeletons, morph targets, animation, point/directional lights, unlit, uv transforms. Every ignored feature is written to `Loaded::warnings`.
Test models: `python3 -I bench/models/uret.py 500 2000`; compare with `node run.mjs rustgen:static:@ozellik webgpu:static:@ozellik --shot=/tmp/x` and `bench/fark.py`.

## Not there (yet)
Custom tone curves, per-material environment maps, cube/EXR/KTX2 maps, the VSM and basic shadow filters, cascaded shadows, colour and tangent morphs in glTF, Draco/meshopt/KTX2, spot lights, a WebGL2 fallback. What the JavaScript side lacks: [js/README.md](js/README.md). Textures also stay in CPU memory.

Design: [docs/DESIGN.md](docs/DESIGN.md). Lean proofs: `.lean-algo/`. The shading is adapted from three.js (MIT, `crates/rustgen-render/src/shaders/three-LICENSE`).
