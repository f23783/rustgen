// AnimationMixer. Zamanlama (ağırlık, geçiş, döngü, olaylar) three.js'in kendi kodudur; konum, dönüş ve ölçeği Rust örnekler ve karıştırır.
// Başka özelliklerin izleri (malzeme, görünürlük, `.position[x]`) three.js'in JS yolunda kalır.
import { NativeClip, NativeMixer } from './native.js';
import { floats, stage, values, words } from './stage.js';
import { DRIVEN, QUAT, SCALE } from './node.js';
import { warn } from './warn.js';
import * as C from '../three/constants.js';
import { AnimationAction as ThreeAction } from '../three/animation/AnimationAction.js';
import { AnimationClip } from '../three/animation/AnimationClip.js';
import { AnimationMixer as ThreeMixer } from '../three/animation/AnimationMixer.js';
import { PropertyBinding } from '../three/animation/PropertyBinding.js';
import { QuaternionKeyframeTrack } from '../three/animation/tracks/QuaternionKeyframeTrack.js';
import { VectorKeyframeTrack } from '../three/animation/tracks/VectorKeyframeTrack.js';
import { Interpolant } from '../three/math/Interpolant.js';

const NONE = 0xffffffff, LAYER = 8, CHANNELS = { position: 0, quaternion: 1, scale: 2 }, NAMES = Object.keys(CHANNELS);

/** Bir karıştırıcının wasm'daki yarısı. `epoch` her hesapta artar; düğümler değerlerini ancak okununca çeker. */
class Driver {
  constructor() { this.native = new NativeMixer(); this.nodes = []; this.slots = new Map(); this.free = []; this.tables = []; this.indirect = new Set(); this.epoch = 0; this.live = 0; }
  /** Hedefin yuvası. `refs`: onu kullanan, önbellekteki eylem izleri. */
  slot(node) {
    let s = this.slots.get(node); if (s === undefined) { const target = this.free.pop() ?? this.nodes.length; this.slots.set(node, s = { node, target, bindings: this.tables[target] ??= [NONE, NONE, NONE], uses: [0, 0, 0], original: [null, null, null], refs: 0, seen: 0 }); this.nodes[target] = node; } return s;
  }
  bind(node, channel) { const s = this.slot(node); s.refs++; if (s.bindings[channel] === NONE) s.bindings[channel] = this.native.bind(s.target, channel); return s; }
  unbind(slot) { if (--slot.refs > 0) return; this.slots.delete(slot.node); this.nodes[slot.target] = undefined; this.free.push(slot.target); }
  read(node) {
    const changed = this.native.read(node._slot.target, node._seen), a = node._a, o = node._o, f = values(); node._seen = this.epoch; if (changed === 0) return;   // duran animasyon elle yazılanı ezmez
    if (changed & 1) { a[o] = f[0]; a[o + 1] = f[1]; a[o + 2] = f[2]; } if (changed & 2) { for (let i = 0; i < 4; i++) a[o + QUAT + i] = f[4 + i]; node._turned(); } if (changed & 4) { for (let i = 0; i < 3; i++) a[o + SCALE + i] = f[8 + i]; } node._posed();
  }
  start(items) {
    const saved = []; for (const { node, slot, channel } of items) if (slot.uses[channel]++ === 0) { const v = node[NAMES[channel]], old = slot.original[channel] = [v.x, v.y, v.z, channel === 1 ? v.w : 0]; saved.push(slot.bindings[channel], ...old); this.live++; }
    for (const { node, slot } of items) {
      if (node._driver === null) { node._driver = this; node._state |= DRIVEN; node._slot = slot; node._seen = this.epoch; node._bridge?.link(this); }
      else if (node._driver !== this && !this.indirect.has(slot)) { this.indirect.add(slot); slot.seen = this.epoch; }   // düğümü başka karıştırıcı sürüyor: değerler elle yazılır, son güncellenen geçerli olur
    }
    stage(saved.length); for (let k = 0; k < saved.length; k += 5) { words[k] = saved[k]; for (let i = 1; i < 5; i++) floats[k + i] = saved[k + i]; } this.native.start(saved.length / 5);
  }
  stop(items) {
    for (const { node, slot, channel } of items) {
      if (--slot.uses[channel] > 0) continue; if (node._driver === this) node._pull(); this.live--; this.native.stop(slot.bindings[channel]); node[NAMES[channel]].set(...slot.original[channel]); if (slot.uses.some(u => u > 0)) continue;
      this.indirect.delete(slot); if (node._driver === this) { node._driver = null; node._state &= ~DRIVEN; node._slot = null; node._bridge?.link(this); }
    }
  }
  evaluate(layers) {
    stage(layers.length * LAYER); let k = 0;
    for (const { action, value, slot, channel } of layers) {
      if (value === null && action._native < 0) continue;   // bir olay dinleyicisi eylemi bıraktı
      words[k + 1] = action.blendMode === C.AdditiveAnimationBlendMode ? 1 : 0; floats[k + 2] = action._effectiveWeight;
      if (value === null) { const t = action._clipTime, high = Math.fround(t); words[k] = action._native; floats[k + 3] = high; floats[k + 4] = t - high; } else { words[k] = NONE; words[k + 3] = slot.bindings[channel]; for (let i = 0; i < 4; i++) floats[k + 4 + i] = value[i] ?? 0; } k += LAYER;
    }
    this.epoch = this.native.evaluate(k / LAYER);
    for (const s of this.indirect) { const changed = this.native.read(s.target, s.seen), f = values().slice(); s.seen = this.epoch; for (let c = 0; c < 3; c++) if (changed >> c & 1) s.node[NAMES[c]].set(f[c * 4], f[c * 4 + 1], f[c * 4 + 2], f[c * 4 + 3]); }
  }
}

/** glTF kübik izi; three.js `GLTFCubicSplineInterpolant`. Yalnız `AnimationUtils` gibi JS kodu izi örneklerse çalışır. */
class CubicSpline extends Interpolant {
  copySampleValue_(index) { const r = this.resultBuffer, n = this.valueSize, o = index * n * 3 + n; for (let i = 0; i < n; i++) r[i] = this.sampleValues[o + i]; return r; }
  interpolate_(i1, t0, t, t1) {
    const r = this.resultBuffer, v = this.sampleValues, n = this.valueSize, d = t1 - t0, p = (t - t0) / d, p2 = p * p, p3 = p2 * p, b = i1 * n * 3, a = b - n * 3, s2 = -2 * p3 + 3 * p2, s3 = p3 - p2, s0 = 1 - s2, s1 = s3 - p2 + p;
    for (let i = 0; i < n; i++) r[i] = s0 * v[a + i + n] + s1 * v[a + i + n * 2] * d + s2 * v[b + i + n] + s3 * v[b + i] * d; if (n === 4) { const l = Math.hypot(r[0], r[1], r[2], r[3]) || 1; for (let i = 0; i < 4; i++) r[i] /= l; } return r;
  }
}
function cubic(result) { return new CubicSpline(this.times, this.values, this.getValueSize() / 3, result); }   // `this` iz: kopyalanan iz kendi değerlerini okur
cubic.isInterpolantFactoryMethodGLTFCubicSpline = true;
export function gltfTracks(asset, animation, byNode) {
  const w = asset.animation_tracks(animation), times = [], out = [];
  for (let i = 0; i * 4 < w.length; i++) {
    const [node, channel, kind, owner] = w.subarray(i * 4, i * 4 + 4), target = byNode.get(node); times.push(owner === i ? asset.track_times(animation, i) : times[owner]); if (target === undefined) continue;
    const values = asset.track_values(animation, i), t = new (channel === 1 ? QuaternionKeyframeTrack : VectorKeyframeTrack)(`${target.name || target.uuid}.${NAMES[channel]}`, times[i], values, kind === 0 ? C.InterpolateDiscrete : C.InterpolateLinear); t.times = times[i]; t.values = values; if (kind === 2) t.createInterpolant = cubic; out.push(t);
  }
  return out;
}

function digest(h, array) { const u = new Uint32Array(array.buffer, array.byteOffset, array.length); for (let i = 0; i < u.length; i++) h = Math.imul(h ^ u[i], 0x01000193); return h; }
const compiled = new WeakMap();
/**
 * Klibi yollara ayırır: `items` Rust'ta örneklenir, `soft` JS'te örneklenip Rust'ta karıştırılır (yumuşak eğriler), `rest` bütünüyle three.js'indir.
 * Sonuç, klibi oynatan bütün karıştırıcılarda ortaktır; izlerin içeriği değiştiyse yeni eylem yeniden derler.
 */
function compile(clip) {
  let key = clip.tracks.length; const items = [], soft = [], rest = [], kinds = { [C.InterpolateDiscrete]: 0, [C.InterpolateLinear]: 1 };
  for (const track of clip.tracks) {
    const path = PropertyBinding.parseTrackName(track.name), channel = CHANNELS[path.propertyName], whole = channel !== undefined && path.propertyIndex === undefined && (path.objectName === undefined || (path.objectName === 'bones' && path.objectIndex !== undefined)) && track.ValueTypeName === (channel === 1 ? 'quaternion' : 'vector');
    if (!whole) { rest.push(track); continue; } const kind = track.createInterpolant.isInterpolantFactoryMethodGLTFCubicSpline ? 2 : kinds[track.getInterpolation?.()], size = (channel === 1 ? 4 : 3) * (kind === 2 ? 3 : 1);
    if (kind === undefined || !(track.times instanceof Float32Array) || !(track.values instanceof Float32Array) || track.values.length !== track.times.length * size) { soft.push({ track, path, channel }); continue; }
    items.push({ track, path, channel, kind }); key = digest(digest(Math.imul(key ^ kind, 31) + track.times.length, track.times), track.values); for (let i = 0; i < track.name.length; i++) key = Math.imul(key ^ track.name.charCodeAt(i), 0x01000193);
  }
  const old = compiled.get(clip); if (old !== undefined && old.key === key && old.items.length === items.length) return { ...old, soft, rest };
  const pick = f => items.map(f), native = items.length === 0 ? null : new NativeClip(Uint32Array.from(pick(i => i.channel)), Uint32Array.from(pick(i => i.kind)), pick(i => i.track.times), pick(i => i.track.values)), c = { key, items, native }; compiled.set(clip, c); return { ...c, soft, rest };
}

/** three.js `PropertyBinding.bind`'ın düğüm bulma kuralı; adlar her eylemde bir kez dizinlenir. */
function finder(root) {
  const names = new Map(), first = n => { if (n?.name && !names.has(n.name)) names.set(n.name, n); }; for (const b of root.skeleton?.bones ?? []) first(b); root.traverse(n => { if (n !== root) first(n); });
  return ({ nodeName: name, objectName, objectIndex }) => {
    const node = !name || name === '.' || name === '-1' || name === root.name || name === root.uuid ? root : names.get(name) ?? PropertyBinding.findNode(root, name); if (!node || objectName === undefined) return node ?? null;
    const bones = node.skeleton?.bones ?? []; return bones.find(b => b.name === objectIndex) ?? bones[objectIndex] ?? null;
  };
}

export class AnimationAction extends ThreeAction {
  constructor(mixer, clip, localRoot = null, blendMode = clip.blendMode) {
    const root = localRoot ?? mixer._root, plan = root.isAnimationObjectGroup ? { items: [], soft: [], rest: clip.tracks, native: null } : compile(clip); super(mixer, { tracks: plan.rest, blendMode }, localRoot, blendMode);
    this._clip = clip; this._rest = { tracks: plan.rest }; this._plan = plan; this._items = null; this._soft = []; this._native = -1; this._clipTime = 0;
  }
  /** Hedefler ilk oynatmada aranır, three.js'teki gibi. */
  _resolve() {
    const { items, soft, native } = this._plan, find = finder(this.getRoot()), bound = []; const take = ({ track, path, channel }) => {
      const node = find(path); if (!node?.isObject3D) { warn(`animasyon izinin hedefi yok: ${track.name}`); return null; } const b = { node, slot: this._mixer._driver.bind(node, channel), channel }; bound.push(b); return b;
    };
    const bindings = Uint32Array.from(items, i => { const b = take(i); return b === null ? NONE : b.slot.bindings[b.channel]; }); for (const s of soft) { const b = take(s); if (b === null) continue; const interpolant = s.track.createInterpolant(null); interpolant.resultBuffer = new Float64Array(s.channel === 1 ? 4 : 3); interpolant.settings = this._interpolantSettings; this._soft.push({ ...b, interpolant }); }
    this._items = bound; if (native !== null) this._native = this._mixer._driver.native.add_action(native, bindings);
  }
  _release() { if (this._items === null) return; const d = this._mixer._driver; for (const { slot } of this._items) d.unbind(slot); if (this._native >= 0) d.native.remove_action(this._native); this._native = -1; this._items = null; this._soft = []; }
  _setEndings(start, end, pingPong) { super._setEndings(start, end, pingPong); for (const s of this._soft) s.interpolant._cachedIndex = 0; }
  _updateTime(delta) { return this._clipTime = super._updateTime(delta); }
  _update(time, delta, direction, index) {
    super._update(time, delta, direction, index); if (this._items === null || !(this._effectiveWeight > 0)) return; const layers = this._mixer._layers;
    if (this._native >= 0) layers.push({ action: this, value: null }); for (const { interpolant, slot, channel } of this._soft) layers.push({ action: this, value: interpolant.evaluate(this._clipTime), slot, channel });
  }
}

export class AnimationMixer extends ThreeMixer {
  constructor(root) { super(root); this._driver = null; this._layers = []; }
  /** three.js `clipAction`, bizim eylem sınıfımızla. */
  clipAction(clip, optionalRoot, blendMode) {
    const root = optionalRoot || this._root, object = typeof clip === 'string' ? AnimationClip.findByName(root, clip) : clip, known = this._actionsByClip.get(object !== null ? object.uuid : clip); blendMode ??= object !== null ? object.blendMode : C.NormalAnimationBlendMode;
    const old = known?.actionByRoot.get(root.uuid); if (old !== undefined && old.blendMode === blendMode) return old; const use = object ?? known?.knownActions[0]._clip ?? null; if (use === null) return null;
    const action = new AnimationAction(this, use, optionalRoot, blendMode); this._bindAction(action); this._addInactiveAction(action, use.uuid, root.uuid); return action;
  }
  // Yalnız `rest` izleri three.js'in bağlarını kullanır.
  _bindAction(action) { const clip = action._clip; action._clip = action._rest; try { super._bindAction(action, null); } finally { action._clip = clip; } }
  _activateAction(action) {
    const idle = !this._isActiveAction(action); super._activateAction(action); if (!idle || action._plan.items.length + action._plan.soft.length === 0) return;
    this._driver ??= new Driver(); if (action._items === null) action._resolve(); this._driver.start(action._items);
  }
  _deactivateAction(action) { if (this._isActiveAction(action) && action._items !== null) this._driver.stop(action._items); super._deactivateAction(action); }
  _removeInactiveAction(action) { super._removeInactiveAction(action); action._release(); }
  uncacheClip(clip) { const known = [...this._actionsByClip.get(clip.uuid)?.knownActions ?? []]; super.uncacheClip(clip); for (const a of known) a._release(); }
  /** three.js `update`; Rust'ın hesabı, JS bağları yazılmadan önce yapılır ki `.position[x]` gibi izler sonra gelsin. */
  update(delta) {
    delta *= this.timeScale; this._layers.length = 0; const actions = this._actions, count = this._nActiveActions, time = this.time += delta, direction = Math.sign(delta), index = this._accuIndex ^= 1;
    for (let i = 0; i !== count; i++) actions[i]._update(time, delta, direction, index); if (this._driver !== null && this._driver.live > 0) this._driver.evaluate(this._layers);
    const bindings = this._bindings, bound = this._nActiveBindings; for (let i = 0; i !== bound; i++) bindings[i].apply(index); return this;
  }
}
