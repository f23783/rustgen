// JS sahnesi ile wasm'daki sahne arasındaki tek geçit. Değişiklikler listelerde birikir; `sync` onları ortak bir ara bellekle topluca aktarır.
import { memory, NativeImage, NativeScene } from './native.js';
import { ANGLES, DIRTY, EULER, MANUAL, QUAT, SCALE } from './node.js';
import { warn } from './warn.js';
import { Vector3 } from '../three/math/Vector3.js';
import { Quaternion } from '../three/math/Quaternion.js';
import * as C from '../three/constants.js';

const NONE = 0xffffffff, BATCH = 0x80000000, TAU = 2 * Math.PI;
const ADD = 15, MOVE = 11, MATERIAL = 56, LIGHT = 22;
const wrap = v => v > 100 || v < -100 ? v % TAU : v;   // büyük açı f32'de titrer
const a3 = new Vector3(), b3 = new Vector3(), q4 = new Quaternion(), xAxis = new Vector3(), yAxis = new Vector3();

let words = new Uint32Array(0), floats = new Float32Array(0);
/** wasm'daki ara belleğin iki görünümü. Bellek büyürse eski görünümler kopar, bu yüzden her aktarımdan önce çağrılır. */
function stage(native, count) {
  const at = native.reserve(count);
  if (words.buffer !== memory.buffer || words.byteOffset !== at || words.length < count) { words = new Uint32Array(memory.buffer, at, count); floats = new Float32Array(memory.buffer, at, count); }
}
/** `k`'dan başlayarak konum (3), dönüş (4), ölçek (3) yazar; dönüş türünü döndürür: 0 dördey, 1–6 Euler sırası. */
function transform(node, k) {
  if ((node._state & MANUAL) !== 0) return manual(node, k);
  const a = node._a, o = node._o, f = floats, e = (node._state & ANGLES) !== 0; f[k] = a[o]; f[k + 1] = a[o + 1]; f[k + 2] = a[o + 2];
  if (e) { f[k + 3] = wrap(a[o + EULER]); f[k + 4] = wrap(a[o + EULER + 1]); f[k + 5] = wrap(a[o + EULER + 2]); } else { f[k + 3] = a[o + QUAT]; f[k + 4] = a[o + QUAT + 1]; f[k + 5] = a[o + QUAT + 2]; f[k + 6] = a[o + QUAT + 3]; }
  f[k + 7] = a[o + SCALE]; f[k + 8] = a[o + SCALE + 1]; f[k + 9] = a[o + SCALE + 2]; node._state &= ~DIRTY;
  return e ? node._order + 1 : 0;
}

function manual(node, k) { node._matrix.decompose(a3, q4, b3); floats.set([a3.x, a3.y, a3.z, q4.x, q4.y, q4.z, q4.w, b3.x, b3.y, b3.z], k); node._state &= ~DIRTY; return 0; }

// --- Kaynaklar: her JS kaynağının, kullanıldığı her sahnede bir yeri (home) vardır. ---
class Pool { next = 0; free = []; take() { return this.free.pop() ?? this.next++; } }
/** Kaynak yerini zayıf tutar: ortak bir malzeme, artık kullanılmayan sahneyi bellekte tutmasın. Yeri yaşatan sahnenin köprüsüdür (`homes`). */
function homes(owner) { const list = []; for (const ref of owner._homes ?? []) { const h = ref.deref(); if (h !== undefined) list.push(h); } return list; }
/** three.js'teki gibi: dispose GPU kopyasını bırakır. Hâlâ kullanan varsa son kullanan gidince bırakılır. */
function disposed({ target }) { for (const h of homes(target)) if (h.uses === 0) h.kind.drop(h); else h.doomed = true; }
function release(h) { if (--h.uses === 0 && h.doomed) h.kind.drop(h); }
class Kind {
  constructor(name) { this.name = name; }
  use(bridge, owner) {
    for (const ref of owner._homes ??= []) { const h = ref.deref(); if (h?.bridge === bridge) { h.uses++; return h; } }
    const h = { bridge, owner, kind: this, id: bridge.pools[this.name].take(), uses: 1, doomed: false, dirty: false, maps: null, merged: null, seen: null };
    owner._homes = owner._homes.filter(ref => ref.deref() !== undefined); owner._homes.push(new WeakRef(h)); bridge.homes.add(h); owner.addEventListener?.('dispose', disposed); this.create(h); return h;
  }
  /** Bozuk kaynak aktarımı yarıda kesmez: yeri boş kalır, hata kare sonunda atılır. */
  tryUpload(h) { try { this.upload(h); } catch (e) { h.bridge.native['clear_' + this.name](h.id); h.bridge.errors.push(e); } }
  drop(h) { h.owner._homes = h.owner._homes.filter(ref => ref.deref() !== h); h.bridge.homes.delete(h); h.bridge.pools[this.name].free.push(h.id); this.destroy(h); }
}

const KEYS = ['position', 'normal', 'uv', 'uv1', 'color', 'tangent'], SIZE = [3, 3, 2, 2, 4, 4];
function numbers(attribute, size, count) {
  if (attribute === undefined) return undefined;
  if (attribute.count < count) throw Error(`rustgen: geometri niteliklerinin uzunluğu farklı (${attribute.count} < ${count})`);
  if (attribute.itemSize === size && attribute.array instanceof Float32Array && !attribute.isInterleavedBufferAttribute) return attribute.array.subarray(0, count * size);
  const out = new Float32Array(count * size), n = Math.min(size, attribute.itemSize);
  for (let i = 0; i < count; i++) { for (let c = 0; c < n; c++) out[i * size + c] = attribute.getComponent(i, c); if (size === 4 && n === 3) out[i * 4 + 3] = 1; }
  return out;
}
const version = a => a.version ?? a.data.version;   // iç içe nitelikte sürüm ortak tampondadır
/** Geometrinin nitelikleri ve sürümleri; `changed` bununla karşılaştırır. */
export function snapshot(g) { const a = g.attributes, all = [a.position, a.normal, a.uv, a.uv1, a.color, a.tangent, g.index ?? undefined]; return [...all, ...all.map(x => x && version(x))]; }
const geometryKind = new class extends Kind {
  create(h) { h.bridge.geometries.add(h); this.tryUpload(h); }
  destroy(h) { h.bridge.geometries.delete(h); h.bridge.native.clear_geometry(h.id); }
  // Kare başına, kullanılan her geometri için çalışır: açılmış karşılaştırma, ayırma yok.
  changed(h) {
    const g = h.owner; if (g._data !== undefined && !g._opened) return false; const s = h.seen ?? g._base, a = g.attributes, i = g.index;
    return a.position !== s[0] || a.normal !== s[1] || a.uv !== s[2] || a.uv1 !== s[3] || a.color !== s[4] || a.tangent !== s[5] || i !== (s[6] ?? null) ||
      (s[0] !== undefined && version(s[0]) !== s[7]) || (s[1] !== undefined && version(s[1]) !== s[8]) || (s[2] !== undefined && version(s[2]) !== s[9]) || (s[3] !== undefined && version(s[3]) !== s[10]) ||
      (s[4] !== undefined && version(s[4]) !== s[11]) || (s[5] !== undefined && version(s[5]) !== s[12]) || (i !== null && i.version !== s[13]);
  }
  /** glTF geometrisi düzenlenene kadar (`seen === null`) wasm'daki verisini paylaşır. */
  upload(h) {
    const g = h.owner; h.seen = null; if (g._data !== undefined && !this.changed(h)) { h.bridge.native.share_geometry(h.id, g._data); return; }
    h.seen = snapshot(g); const p = g.attributes.position; if (p === undefined) { h.bridge.native.clear_geometry(h.id); return; }
    if (g.drawRange.start !== 0 || g.drawRange.count !== Infinity) warn('drawRange desteklenmiyor, geometrinin tamamı çizilir');
    if (Object.keys(g.morphAttributes).length) warn('morph hedefleri desteklenmiyor');
    if (g.attributes.normal === undefined) warn('normal niteliği olmayan geometri yanlış aydınlanır; computeVertexNormals() çağır');
    const [position, ...rest] = KEYS.map((k, i) => numbers(g.attributes[k], SIZE[i], p.count)), i = g.index;
    h.bridge.native.set_geometry(h.id, position, ...rest, i === null ? undefined : i.array instanceof Uint32Array ? i.array.subarray(0, i.count) : Uint32Array.from(i.array.subarray(0, i.count)));
  }
}('geometry');

const wraps = { [C.RepeatWrapping]: 0, [C.ClampToEdgeWrapping]: 1, [C.MirroredRepeatWrapping]: 2 };
/** Örnekleyici ve renk uzayı tek sayıda: aynı kaynağın aynı biçimli kopyaları GPU'da bir kez durur. */
function format(t) {
  const min = t.minFilter, mips = t.generateMipmaps && min !== C.NearestFilter && min !== C.LinearFilter;
  return wraps[t.wrapS] | wraps[t.wrapT] << 2 | (t.magFilter === C.NearestFilter ? 0 : 16) | (min >= C.LinearFilter ? 32 : 0) |
    (mips ? 64 | (min === C.NearestMipmapLinearFilter || min === C.LinearMipmapLinearFilter ? 128 : 0) : 0) | (t.colorSpace === C.SRGBColorSpace ? 256 : 0) | (t.flipY ? 512 : 0);
}
function ready(t) { const i = t.image; return i instanceof NativeImage || i !== null && i !== undefined && (i.width || i.videoWidth) > 0 && i.data !== null && i.complete !== false; }
let canvas;
function pixels(image) {
  const data = image.data; if (data !== undefined) { if ((data instanceof Uint8Array || data instanceof Uint8ClampedArray) && data.length === image.width * image.height * 4) return data; throw Error('rustgen: DataTexture yalnız RGBA8 olabilir'); }
  const w = image.videoWidth || image.width, h = image.videoHeight || image.height; canvas ??= new OffscreenCanvas(1, 1); canvas.width = w; canvas.height = h;
  const c = canvas.getContext('2d', { willReadFrequently: true }); c.drawImage(image, 0, 0, w, h); return c.getImageData(0, 0, w, h).data;
}
const textureKind = new class extends Kind {
  create(h) { this.tryUpload(h); }
  destroy(h) { h.bridge.native.clear_texture(h.id); }
  upload(h) { const { image, format } = h.owner; h.seen = h.owner.source.version; if (image instanceof NativeImage) h.bridge.native.share_texture(h.id, image, format); else h.bridge.native.set_texture(h.id, ...size(image), pixels(image), format); }
}('texture');
function slot(texture) { const f = format(texture), slots = texture.source._slots ??= new Map(); let s = slots.get(f); if (s === undefined) slots.set(f, s = { source: texture.source, format: f, _homes: [], get image() { return this.source.data; } }); return s; }
function textureDisposed({ target }) { for (const s of target.source._slots?.values() ?? []) disposed({ target: s }); }
const size = i => [i.videoWidth || i.width, i.videoHeight || i.height];

const materialKind = new class extends Kind {
  create(h) { h.maps = []; h.dirty = true; h.bridge.materials.push(h); }
  destroy(h) { for (const m of h.maps) h.bridge.dropMap(h, m); h.maps = []; merge(h, null); }
}('material');

// Çizici pürüzü G, metalliği B kanalında tek dokudan okur. Ayrı verilen haritalar birleştirilir; sonucu onu kullanan yerler (home) yaşatır.
function merge(h, merged) { const old = h.merged; if (merged === old) return; if (merged !== null) merged.uses++; h.merged = merged; if (old !== null && --old.uses === 0) { old.texture.dispose(); if (h.owner._merged === old) h.owner._merged = null; } }
/** Malzemenin pürüz-metal dokusu. `inputs`: değişince malzemenin yeniden işlenmesi gereken asıl dokular. */
function metalRough(h, inputs) {
  const m = h.owner, r = m._roughnessMap, t = m._metalnessMap; let a = r !== null && ready(r) ? r : null, b = t !== null && ready(t) ? t : null;
  if (r === t || (t === null && m._metalness === 0)) { merge(h, null); return r; }   // metallik sıfırken B kanalının etkisi yoktur
  for (const x of [r, t]) if (x !== null) inputs.push(x); if (a === null && b === null) { merge(h, null); return null; }
  if (a !== null && b !== null) {
    if (size(a.image).join() !== size(b.image).join()) { warn('roughnessMap ve metalnessMap farklı boyutta; metalnessMap yok sayılır'); b = null; }
    else if (a.channel !== b.channel || !a.matrix.equals(b.matrix)) warn('roughnessMap ve metalnessMap aynı uv dönüşümünü kullanmalı; roughnessMap geçerli');
  }
  const main = a ?? b, key = [a?.source, a?.source.version, b?.source, b?.source.version]; let merged = m._merged;
  if (merged === null || key.some((v, i) => v !== merged.key[i])) {
    const [width, height] = size(main.image), data = new Uint8Array(width * height * 4).fill(255);
    for (const [x, c] of [[a, 1], [b, 2]]) if (x !== null) { const p = pixels(x.image); for (let i = c; i < data.length; i += 4) data[i] = p[i]; }
    const texture = new main.constructor(); texture.image = { data, width, height }; merged = m._merged = { key, texture, uses: 0 };
  }
  const { texture } = merged; for (const k of ['wrapS', 'wrapT', 'magFilter', 'minFilter', 'generateMipmaps', 'flipY', 'channel']) texture[k] = main[k];
  texture.matrixAutoUpdate = false; texture.matrix.copy(main.matrix); merge(h, merged); return texture;
}

export class Bridge {
  constructor(scene) {
    this.scene = scene; this.native = new NativeScene(); this.nodes = []; this.lights = new Set(); this.count = 0; this.rooted = false; this.homes = new Set(); this.layered = new Set(); this.mask = 1;
    this.tree = []; this.moved = []; this.flags = []; this.meshes = []; this.materials = []; this.errors = [];
    this.pools = { geometry: new Pool(), texture: new Pool(), material: new Pool() }; this.geometries = new Set(); this.textures = new Map(); this.maps = new Map();
    scene._bridge = this; scene._state &= ~DIRTY; this.fresh = scene.children.slice(); if (scene._placed()) scene._touch(0, 0); else scene._state &= ~DIRTY; if (!scene.visible || scene.isMesh || scene.isLight) this.flags.push(scene);
  }
  /** Kök başka bir ağaca giriyor: bu köprünün bildiği her şey bırakılır. */
  retire() {
    for (const n of this.nodes) if (n !== undefined) this.forget(n);
    for (const n of [...this.fresh, ...this.tree]) if (n._bridge === this) n._bridge = null; this.scene._bridge = null; this.scene._id = -1;
  }
  forget(n) { this.nodes[n._id] = undefined; n._id = -1; n._bridge = null; n._state &= ~DIRTY; if (n.isLight) this.lights.delete(n); this.layered.delete(n); if (n._used) { n._used.forEach(release); n._used = null; } }

  // --- Ağaç ---
  attached(node) { let p = node; while (p.parent !== null) p = p.parent; return p === this.scene; }
  /** `roots`: sahneye bağlı ama henüz wasm'da olmayan alt ağaçlar. Ebeveyn çocuktan önce yazılır. */
  add(roots) {
    const list = [], parents = [], elsewhere = [];
    for (const root of roots) {
      if (root._bridge === this || root.parent === null || (root.parent !== this.scene && root.parent._bridge !== this)) continue;   // bekleyen ebeveyn kendi ağacıyla ekler
      const first = list.length; if (root._bridge !== null) { elsewhere.push(root); continue; }
      root._bridge = this; list.push(root); parents.push(root.parent === this.scene ? this.root() : root.parent._id);
      for (let i = first; i < list.length; i++) if (list[i]._c !== null) for (const c of list[i]._c) if (c._bridge === null) { c._bridge = this; list.push(c); parents.push(BATCH + i); } else if (c._bridge !== this) elsewhere.push(c);
    }
    if (list.length > 0) {
      for (const n of list) { if (n._layers !== null) this.layered.add(n); if (n.isMesh) this.record(n); } stage(this.native, list.length * ADD);
      for (let i = 0, k = 0; i < list.length; i++, k += ADD) { const n = list[i]; words[k] = parents[i]; this.ids(n, k + 1); words[k + 3] = n._flags; words[k + 4] = transform(n, k + 5); }
      this.native.add(list.length); stage(this.native, list.length * ADD);
      for (let i = 0; i < list.length; i++) { const n = list[i]; n._id = words[i]; this.nodes[n._id] = n; if (n.isLight) this.lights.add(n); }
      this.count += list.length;
    }
    return elsewhere;
  }
  /** Düğümün geometri ve malzeme numarası. Kameranın görmediği katmandaki mesh çocukları etkilemeden boş düğüm olur. */
  ids(n, k) { const u = n.isMesh && (n._shown = this.seen(n)) ? n._used : null; words[k] = u === null ? NONE : u[0].id; words[k + 1] = u === null ? NONE : u[1].id; }
  seen(n) { return ((n._layers === null ? 1 : n._layers.mask) & this.mask) !== 0; }
  record(mesh) { return mesh._used = [geometryKind.use(this, mesh._geometry), materialKind.use(this, mesh._material)]; }
  root() { return this.rooted ? this.scene._id : NONE; }
  /** Sahnenin kendisi kıpırdadıysa bütün üst düğümler onun altına alınır. Çoğu sahnede hiç gerekmez. */
  needRoot() {
    if (this.rooted) return; const s = this.scene; if (s.isMesh) this.record(s); stage(this.native, ADD); words[0] = NONE; this.ids(s, 1); words[3] = s._flags; words[4] = transform(s, 5); this.native.add(1); stage(this.native, 1);
    s._id = words[0]; this.nodes[s._id] = s; this.rooted = true; if (s.isLight) this.lights.add(s); for (const c of s.children) if (c._bridge === this) this.tree.push(c);
  }
  syncTree() {
    for (let again = this.fresh; again.length > 0 || this.tree.length > 0;) {
      const queued = this.tree, old = queued.filter(n => n._bridge === this), elsewhere = this.add([...again, ...queued].filter(n => n._bridge !== this && this.attached(n))); this.tree = []; this.fresh = again = [];
      const stay = old.filter(n => this.attached(n)), gone = old.filter(n => !this.attached(n)), later = [];   // later: ebeveyni hâlâ öteki sahnede; şimdilik kökte bekler
      if (stay.length > 0) { stage(this.native, stay.length * 2); stay.forEach((n, i) => { words[i * 2] = n._id; words[i * 2 + 1] = n.parent === this.scene ? this.root() : n.parent._bridge === this ? n.parent._id : (later.push(n), NONE); }); this.native.set_parents(stay.length); }
      if (gone.length > 0) this.remove(gone);
      if (elsewhere.length > 0) { for (const b of new Set(elsewhere.map(n => n._bridge))) b?.syncTree(); again = elsewhere; this.tree.push(...later); }
    }
  }
  remove(list) {
    stage(this.native, list.length); list.forEach((n, i) => { words[i] = n._id; }); const count = this.native.remove(list.length); stage(this.native, count); const ids = words.slice(0, count);
    for (const id of ids) this.forget(this.nodes[id]);
    this.count -= count;
  }

  // --- Her karede ---
  /** `mask`: kameranın katmanları. */
  sync(shadows, mask = 1) {
    if (mask !== this.mask) { this.mask = mask; for (const n of this.nodes) if (n?.isMesh && this.seen(n) !== n._shown) this.meshes.push(n); }
    for (const n of this.layered) if (n.isMesh && n._id >= 0 && this.seen(n) !== n._shown) this.meshes.push(n);
    if ((this.scene._state & DIRTY) !== 0 || this.flags.includes(this.scene)) this.needRoot();
    if (this.tree.length > 0 || this.fresh.length > 0) this.syncTree();
    if (this.meshes.length > 0) this.syncMeshes();
    if (this.flags.length > 0) { const list = this.flags.filter(n => n._bridge === this); this.flags = []; stage(this.native, list.length * 2); list.forEach((n, i) => { words[i * 2] = n._id; words[i * 2 + 1] = n._flags; }); this.native.set_flags(list.length); }
    if (this.moved.length > 0) this.syncMoved();
    for (const h of this.geometries) if (geometryKind.changed(h)) geometryKind.tryUpload(h);
    for (const u of this.textures.values()) this.syncTexture(u);
    if (this.materials.length > 0) this.syncMaterials();
    this.syncLights(shadows); this.syncEnvironment();
    if (this.errors.length > 0) { const [first] = this.errors; this.errors = []; throw first; }
  }
  syncMoved() {
    const list = this.moved, n = list.length; stage(this.native, n * MOVE); let k = 0;
    for (let i = 0; i < n; i++) { const node = list[i]; if (node._bridge !== this || (node._state & DIRTY) === 0) continue; const kind = transform(node, k + 1); words[k] = (node._id | kind << 28) >>> 0; k += MOVE; }
    list.length = 0; this.native.set_transforms(k / MOVE);
  }
  syncMeshes() {
    const list = [...new Set(this.meshes)].filter(m => m._bridge === this); this.meshes = []; const old = list.flatMap(m => m._used); list.forEach(m => this.record(m));
    stage(this.native, list.length * 3); list.forEach((m, i) => { words[i * 3] = m._id; this.ids(m, i * 3 + 1); }); this.native.set_meshes(list.length); old.forEach(release);
  }

  // --- Malzeme ve doku ---
  /** `textures`: dokunun son görülen hali, onu izleyen malzemeler ve GPU'da isteyen yuva sayısı. `upload` yanlışsa yalnız izlenir. */
  takeMap(material, texture, upload = true) {
    let u = this.textures.get(texture); if (u === undefined) { this.textures.set(texture, u = { texture, users: new Map(), wanted: 0, version: -1, source: null, sv: -1, format: -1, m: new Float64Array(6), channel: 0, home: null }); texture.addEventListener('dispose', textureDisposed); this.syncTexture(u); }
    if (upload && u.wanted++ === 0) u.home = this.homeOf(u); u.users.set(material, (u.users.get(material) ?? 0) + 1); const home = upload ? u.home : null; if (home !== null) home.uses++; return { u, home, upload };
  }
  dropMap(material, { u, home, upload }) {
    if (home !== null) release(home); if (upload && --u.wanted === 0 && u.home !== null) { release(u.home); u.home = null; }
    const n = u.users.get(material) - 1; if (n > 0) u.users.set(material, n); else u.users.delete(material); if (u.users.size === 0) this.textures.delete(u.texture);
  }
  homeOf(u) { if (!ready(u.texture)) return null; const h = textureKind.use(this, slot(u.texture)); if (h.seen !== u.texture.source.version) textureKind.tryUpload(h); return h; }
  syncTexture(u) {
    const t = u.texture, m = u.m; if (t.matrixAutoUpdate) t.updateMatrix(); const e = t.matrix.elements; let changed = false;
    if (t.version !== u.version || t.source !== u.source || t.source.version !== u.sv || format(t) !== u.format) {
      const old = u.home, replaced = u.source !== null && u.source !== t.source; u.version = t.version; u.source = t.source; u.sv = t.source.version; u.format = format(t); changed = true;
      if (t.anisotropy > 1) warn('Texture.anisotropy desteklenmiyor'); if (t.channel > 1) warn('Texture.channel yalnız 0 ya da 1 olabilir');
      if (u.wanted > 0) u.home = this.homeOf(u); if (old !== null) { if (replaced && old !== u.home) old.doomed = true; release(old); }   // eski kaynağa artık bu dokudan ulaşılamaz
    }
    if (e[0] !== m[0] || e[3] !== m[1] || e[6] !== m[2] || e[1] !== m[3] || e[4] !== m[4] || e[7] !== m[5] || t.channel !== u.channel) { m[0] = e[0]; m[1] = e[3]; m[2] = e[6]; m[3] = e[1]; m[4] = e[4]; m[5] = e[7]; u.channel = t.channel; changed = true; }
    if (changed) for (const h of u.users.keys()) h.owner._touch();
  }
  syncMaterials() {
    const list = this.materials.filter(h => this.homes.has(h)); this.materials = [];
    for (const h of list) {
      h.dirty = false; const m = h.owner, old = h.maps, inputs = []; let mixed = null; h.maps = [];
      if (!m.isMeshBasicMaterial) try { mixed = metalRough(h, inputs); } catch (e) { merge(h, null); this.errors.push(e); }
      h.slots = [m._map, mixed, m._normalMap, m._aoMap, m._emissiveMap].map(t => { if (!t) return null; const taken = this.takeMap(h, t); h.maps.push(taken); return taken; });
      for (const t of inputs) h.maps.push(this.takeMap(h, t, false)); for (const x of old) this.dropMap(h, x);
    }
    stage(this.native, list.length * MATERIAL); floats.fill(0, 0, list.length * MATERIAL);
    list.forEach((h, i) => {
      const m = h.owner, k = i * MATERIAL, f = floats, c = m._color; words[k] = h.id; words[k + 1] = m._bits(); f[k + 2] = m._alphaTest; f[k + 3] = c._r; f[k + 4] = c._g; f[k + 5] = c._b;
      if (!m.isMeshBasicMaterial) { const e = m._emissive, s = m._emissiveIntensity; f[k + 6] = e._r * s; f[k + 7] = e._g * s; f[k + 8] = e._b * s; f[k + 9] = m._roughness; f[k + 10] = m._metalness; f[k + 12] = m._normalScale._x; f[k + 13] = m._normalScale._y; f[k + 14] = m._aoMapIntensity; }
      f[k + 11] = m._opacity; h.slots.forEach((s, j) => { const at = k + 16 + j * 8; words[at] = s === null || s.home === null ? NONE : s.home.id; if (s !== null) { words[at + 1] = Math.min(s.u.channel, 1); f.set(s.u.m, at + 2); } });
    });
    this.native.set_materials(list.length);
  }

  // --- Işık ve çevre: az sayıda, her karede yeniden yazılır ---
  syncLights(shadows) {
    stage(this.native, this.lights.size * LIGHT); let k = 0; const f = floats;
    for (const l of this.lights) {
      let p = l; while (p !== null && p.visible) p = p.parent; if (p !== null || !this.seen(l)) continue; const c = l.color, s = l.intensity;
      f.fill(0, k, k + LIGHT); words[k] = l.isAmbientLight ? 0 : l.isDirectionalLight ? 1 : 2; f[k + 1] = c.r * s; f[k + 2] = c.g * s; f[k + 3] = c.b * s;
      if (!l.isAmbientLight) {
        a3.setFromMatrixPosition(l.matrixWorld); if (l.isPointLight) { f[k + 4] = a3.x; f[k + 5] = a3.y; f[k + 6] = a3.z; f[k + 7] = l.distance; f[k + 8] = l.decay; }
        else { b3.setFromMatrixPosition(l.target.matrixWorld); b3.subVectors(a3, b3); if (b3.lengthSq() === 0) b3.z = 1; b3.normalize(); f[k + 4] = b3.x; f[k + 5] = b3.y; f[k + 6] = b3.z; }
        if (shadows && l.castShadow) {
          const h = l.shadow, v = h.camera; words[k + 9] = 1; words[k + 10] = h.mapSize.x; if (h.mapSize.x !== h.mapSize.y) warn('shadow.mapSize kare olmalı; genişliği kullanılır');
          f[k + 11] = h.bias; f[k + 12] = h.normalBias; f[k + 13] = h.radius; f[k + 14] = h.intensity; f[k + 15] = v.near; f[k + 16] = v.far;
          if (l.isDirectionalLight) {   // simetrik olmayan kutu, kamerayı yana kaydırmakla aynıdır
            const x = (v.left + v.right) / 2, y = (v.top + v.bottom) / 2; if (x !== 0 || y !== 0) { yAxis.set(0, 1, 0); xAxis.crossVectors(yAxis, b3); if (xAxis.lengthSq() === 0) xAxis.set(1, 0, 0); xAxis.normalize(); yAxis.crossVectors(b3, xAxis); a3.addScaledVector(xAxis, x).addScaledVector(yAxis, y); }
            f[k + 17] = a3.x; f[k + 18] = a3.y; f[k + 19] = a3.z; f[k + 20] = (v.right - v.left) / 2 / v.zoom; f[k + 21] = (v.top - v.bottom) / 2 / v.zoom;
          }
        }
      }
      k += LIGHT;
    }
    this.native.set_lights(k / LIGHT);
  }
  map(texture) {
    if (!ready(texture)) return -1; const known = this.maps.get(texture), i = texture.image; if (known?.version === texture.version) return known.id; let id = -1;
    try {
      const { data } = i; if (data instanceof Float32Array) throw Error('rustgen: ortam haritası RGBA half float ya da RGBA8 olmalı');
      id = data instanceof Uint16Array ? this.native.add_environment(i.width, i.height, data, !texture.flipY) : this.native.add_environment_rgba(...size(i), pixels(i), texture.colorSpace === C.SRGBColorSpace, !texture.flipY);
    } catch (e) { this.errors.push(e); }
    this.maps.set(texture, { version: texture.version, id }); return id;
  }
  syncEnvironment() {
    const s = this.scene, b = s.background, n = this.native, turn = e => q4.setFromEuler(e);
    if (b?.isColor) n.set_background(b.r, b.g, b.b); else n.set_background(0, 0, 0);
    const sky = b?.isTexture ? b.mapping === C.EquirectangularReflectionMapping ? this.map(b) : (warn('scene.background dokusu EquirectangularReflectionMapping olmalı'), -1) : -1, light = s.environment ? this.map(s.environment) : -1; if (!s.isScene) return;
    turn(s.backgroundRotation); n.set_backdrop(sky, s.backgroundIntensity, q4.x, q4.y, q4.z, q4.w, s.backgroundBlurriness);
    turn(s.environmentRotation); n.set_environment(light, s.environmentIntensity, q4.x, q4.y, q4.z, q4.w);
  }
}
