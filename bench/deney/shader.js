// deney.html'in shader'ları. T: kümedeki en çok üçgen, K: küme içi köşe biti.
const ORTAK = `
struct Frame { vp: mat4x4f, view: mat4x4f, planes: array<vec4f, 6>, n: u32, bos: u32, p0: u32, p1: u32 }
struct World { x: vec4f, y: vec4f, z: vec4f }
struct Mesh { geometry: u32, material: u32 }
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> worlds: array<World>;
@group(0) @binding(2) var<storage, read> meshes: array<Mesh>;
fn dunya(w: World, p: vec3f) -> vec3f { let q = vec4f(p, 1); return vec3f(dot(w.x, q), dot(w.y, q), dot(w.z, q)); }
fn yon(w: World, p: vec3f) -> vec3f { return vec3f(dot(w.x.xyz, p), dot(w.y.xyz, p), dot(w.z.xyz, p)); }`;
const GORUNUR = `
@group(0) @binding(3) var<storage, read> spheres: array<vec4f>;
fn gorunur(slot: u32) -> bool {
  if frame.bos != 0u { return false; }
  let s = spheres[meshes[slot].geometry]; let w = worlds[slot]; let c = dunya(w, s.xyz);
  let k = w.x.xyz*w.x.xyz + w.y.xyz*w.y.xyz + w.z.xyz*w.z.xyz; let r = s.w * sqrt(max(k.x, max(k.y, k.z)));
  for (var i = 0u; i < 6u; i++) { if dot(frame.planes[i].xyz, c) + frame.planes[i].w < -r { return false; } }
  return true;
}`;
export const CULL = ORTAK + GORUNUR + `
struct Draw { count: u32, instances: atomic<u32>, first: u32, base: i32, first_instance: u32 }
@group(0) @binding(4) var<storage, read> node_batch: array<u32>;
@group(0) @binding(5) var<storage, read> batch_base: array<u32>;
@group(0) @binding(6) var<storage, read_write> indirect: array<Draw>;
@group(0) @binding(7) var<storage, read_write> visible: array<u32>;
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3u) {
  if id.x >= frame.n || !gorunur(id.x) { return; }
  let g = node_batch[id.x]; visible[batch_base[g] + atomicAdd(&indirect[g].instances, 1u)] = id.x;
}`;
const ARGS = `struct Args { index_count: atomic<u32>, a: array<u32, 4>, vertex_count: u32, vis: atomic<u32>, b: array<u32, 2>, x: u32, y: atomic<u32>, z: u32 }
struct Item { node: u32, vbase: u32, tri: u32, count: u32 }`;
// A: görünür düğümlerin kümelerini listeler. work.o: indeks yazma yeri.
export const KUME_A = (T, W) => ORTAK + GORUNUR + ARGS + `
struct Work { tri: u32, count: u32, o: u32, pad: u32 }
@group(0) @binding(4) var<storage, read> items: array<Item>;
@group(0) @binding(5) var<storage, read_write> vis: array<vec2u>;
@group(0) @binding(6) var<storage, read_write> work: array<Work>;
@group(0) @binding(7) var<storage, read_write> args: Args;
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3u, @builtin(num_workgroups) g: vec3u) {
  let k = id.x + id.y * g.x * 64u; if k >= frame.p0 { return; }
  let it = items[k]; if !gorunur(it.node) { return; }
  let i = atomicAdd(&args.vis, 1u); let o = atomicAdd(&args.index_count, it.count * 3u);
  vis[i] = vec2u(it.node, it.vbase); work[i] = Work(it.tri, it.count, o, 0u); atomicMax(&args.y, i / ${W}u + 1u);
}`;
// B: görünür küme başına bir iş grubu; indeks = görünür küme no << K | küme içi köşe.
export const KUME_B = (T, K, W) => `
struct Work { tri: u32, count: u32, o: u32, pad: u32 }
@group(0) @binding(0) var<storage, read> work: array<Work>;
@group(0) @binding(1) var<storage, read> tris: array<u32>;
@group(0) @binding(2) var<storage, read> args: array<u32>;
@group(0) @binding(3) var<storage, read_write> idx: array<u32>;
@compute @workgroup_size(${T}) fn main(@builtin(workgroup_id) g: vec3u, @builtin(local_invocation_index) l: u32) {
  let i = g.x + g.y * ${W}u; if i >= args[6] { return; }
  let w = work[i]; if l >= w.count { return; }
  let t = tris[w.tri + l]; let o = w.o + l * 3u; let b = i << ${K}u;
  idx[o] = b | (t & 255u); idx[o + 1u] = b | ((t >> 8u) & 255u); idx[o + 2u] = b | ((t >> 16u) & 255u);
}`;
// Tek aşama: küme başına bir iş grubu hem ayıklar hem yazar.
export const KUME_TEK = (T, K) => ORTAK + GORUNUR + ARGS + `
@group(0) @binding(4) var<storage, read> items: array<Item>;
@group(0) @binding(5) var<storage, read_write> vis: array<vec2u>;
@group(0) @binding(6) var<storage, read> tris: array<u32>;
@group(0) @binding(7) var<storage, read_write> args: Args;
@group(0) @binding(8) var<storage, read_write> idx: array<u32>;
var<workgroup> yer: vec2u;
@compute @workgroup_size(${T}) fn main(@builtin(workgroup_id) g: vec3u, @builtin(num_workgroups) n: vec3u, @builtin(local_invocation_index) l: u32) {
  let k = g.x + g.y * n.x; if k >= frame.p0 { return; }
  let it = items[k];
  if l == 0u { yer = vec2u(0xffffffffu, 0u); if gorunur(it.node) { let i = atomicAdd(&args.vis, 1u); yer = vec2u(i, atomicAdd(&args.index_count, it.count * 3u)); vis[i] = vec2u(it.node, it.vbase); } }
  let y = workgroupUniformLoad(&yer); if y.x == 0xffffffffu || l >= it.count { return; }
  let t = tris[it.tri + l]; let o = y.y + l * 3u; let b = y.x << ${K}u;
  idx[o] = b | (t & 255u); idx[o + 1u] = b | ((t >> 8u) & 255u); idx[o + 2u] = b | ((t >> 16u) & 255u);
}`;
const GOLGELE = `
struct V { @builtin(position) clip: vec4f, @location(0) pos: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) t: vec4f, @location(4) @interpolate(flat) m: u32, @location(5) uv1: vec2f, @location(6) color: vec4f }
fn kose(slot: u32, p: vec3f, n: vec3f, uv: vec2f, t: vec4f, color: vec4f, uv1: vec2f) -> V {
  let w = worlds[slot]; let q = dunya(w, p);
  let x = cross(w.y.xyz, w.z.xyz); let y = cross(w.z.xyz, w.x.xyz); let z = cross(w.x.xyz, w.y.xyz);
  return V(frame.vp * vec4f(q, 1), (frame.view * vec4f(q, 1)).xyz, (frame.view * vec4f(dot(x, n), dot(y, n), dot(z, n), 0)).xyz, uv, vec4f((frame.view * vec4f(yon(w, t.xyz), 0)).xyz, t.w), meshes[slot].material, uv1, color);
}`;
const PIKSEL = `
@group(1) @binding(0) var tc: texture_2d_array<f32>; @group(1) @binding(1) var tr: texture_2d_array<f32>; @group(1) @binding(2) var tn: texture_2d_array<f32>; @group(1) @binding(3) var smp: sampler;
@group(1) @binding(4) var<storage, read> mats: array<vec4f>;
override doku: bool = true;
@fragment fn piksel(v: V) -> @location(0) vec4f {
  let i = i32(v.m); var c = mats[v.m].rgb * v.color.rgb; var rm = vec2f(mats[v.m].w, .3); var n = normalize(v.n);
  if doku { c *= textureSample(tc, smp, v.uv, i).rgb; let o = textureSample(tr, smp, v.uv, i); rm = vec2f(o.g, o.b * .6); let s = textureSample(tn, smp, v.uv, i).xyz * 2 - 1; let t = normalize(v.t.xyz); n = normalize(t * s.x + cross(n, t) * v.t.w * s.y + n * s.z); }
  let e = normalize(-v.pos); let l = normalize((frame.view * vec4f(3, 5, 2, 0)).xyz); let h = normalize(l + e); let a = max(rm.x * rm.x, .002); let a2 = a * a;
  let nl = saturate(dot(n, l)); let nv = saturate(dot(n, e)); let nh = saturate(dot(n, h)); let f0 = mix(vec3f(.04), c, rm.y);
  let d = nh * nh * (a2 - 1) + 1; let g = .5 / max(nl * sqrt(a2 + (1 - a2) * nv * nv) + nv * sqrt(a2 + (1 - a2) * nl * nl), 1e-6); let f = f0 + (1 - f0) * pow(1 - saturate(dot(e, h)), 5);
  let q = 2.5 * nl * (c * (1 - rm.y) / 3.14159 + f * (g * a2 / (3.14159 * d * d))) + .4 / 3.14159 * c;
  return vec4f(pow(max(q, vec3f(0)), vec3f(1 / 2.2)), 1);
}`;
export const CIZ = ORTAK + GOLGELE + PIKSEL + `
@vertex fn ana(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) slot: u32, @location(4) t: vec4f, @location(5) c: vec4f, @location(6) uv1: vec2f) -> V { return kose(slot, p, n, uv, t, c, uv1); }
@vertex fn golge(@location(0) p: vec3f, @location(3) slot: u32) -> @builtin(position) vec4f { return frame.vp * vec4f(dunya(worlds[slot], p), 1); }`;
const CEK = `
@group(0) @binding(3) var<storage, read> vis: array<vec2u>;
@group(0) @binding(4) var<storage, read> vb: array<f32>;
@group(0) @binding(5) var<storage, read> ex: array<f32>;
fn konum(v: u32) -> vec3f { let i = v * 8u; return vec3f(vb[i], vb[i+1u], vb[i+2u]); }
fn hepsi(slot: u32, v: u32) -> V { let i = v * 8u; let j = v * 10u; return kose(slot, konum(v), vec3f(vb[i+3u], vb[i+4u], vb[i+5u]), vec2f(vb[i+6u], vb[i+7u]), vec4f(ex[j], ex[j+1u], ex[j+2u], ex[j+3u]), vec4f(ex[j+4u], ex[j+5u], ex[j+6u], ex[j+7u]), vec2f(ex[j+8u], ex[j+9u])); }`;
export const CIZ_V3 = K => ORTAK + GOLGELE + PIKSEL + CEK + `
@vertex fn ana(@builtin(vertex_index) i: u32) -> V { let c = vis[i >> ${K}u]; return hepsi(c.x, c.y + (i & ${(1 << K) - 1}u)); }
@vertex fn golge(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { let c = vis[i >> ${K}u]; return frame.vp * vec4f(dunya(worlds[c.x], konum(c.y + (i & ${(1 << K) - 1}u))), 1); }`;
export const CIZ_V2 = ORTAK + GOLGELE + PIKSEL + CEK + `
struct Work { tri: u32, count: u32, o: u32, pad: u32 }
@group(0) @binding(6) var<storage, read> work: array<Work>;
@group(0) @binding(7) var<storage, read> tris: array<u32>;
fn bul(i: u32, k: u32) -> u32 { let w = work[k]; let t = min(i / 3u, w.count - 1u); let c = select(i % 3u, 0u, i / 3u >= w.count); return (tris[w.tri + t] >> (8u * c)) & 255u; }
@vertex fn ana(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> V { let c = vis[k]; return hepsi(c.x, c.y + bul(i, k)); }
@vertex fn golge(@builtin(vertex_index) i: u32, @builtin(instance_index) k: u32) -> @builtin(position) vec4f { let c = vis[k]; return frame.vp * vec4f(dunya(worlds[c.x], konum(c.y + bul(i, k))), 1); }`;
