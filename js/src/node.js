// Sahne düğümü. Dönüşümler paylaşılan sayı parçalarında durur; position/rotation/quaternion/scale onlara bakan ince görünümlerdir.
// Bir yazma düğümü kirli listesine koyar; değişmeyen düğüm karede hiç gezilmez.
import { EventDispatcher } from '../three/core/EventDispatcher.js';
import { Object3D as ThreeObject3D } from '../three/core/ThreeObject3D.js';
import { Layers } from '../three/core/Layers.js';
import { Vector3 } from '../three/math/Vector3.js';
import { Euler } from '../three/math/Euler.js';
import { Quaternion } from '../three/math/Quaternion.js';
import { Matrix4 } from '../three/math/Matrix4.js';
import { generateUUID } from '../three/math/MathUtils.js';
import { unsupported } from './warn.js';

// Düğüm başına 13 sayı. Parça, içindeki son düğüm toplanınca kendiliğinden toplanır.
export const SCALE = 3, EULER = 6, QUAT = 9;
const STRIDE = 13, CHUNK = 256;
export const ORDERS = ['XYZ', 'YXZ', 'ZXY', 'ZYX', 'YZX', 'XZY'];
export const VISIBLE = 1, CAST = 2, RECEIVE = 4;
// Düğüm durumu. DIRTY: aktarılmayı bekliyor; ANGLES: açılar esas (yoksa dördey); STALE: öteki dönüş gösterimi eskimiş; MATRIX: `matrix` güncel;
// MANUAL: matrixAutoUpdate kapalı, çizime position/rotation/scale değil `matrix` gider.
// DRIVEN: `_driver` dolu; sık yollar tek sayı okur.
export const DIRTY = 1, ANGLES = 2, MANUAL = 16, DRIVEN = 32;
const STALE = 4, MATRIX = 8;
let chunk, used = CHUNK, nextId = 0;

const like = (Class, Base) => Object.setPrototypeOf(Class.prototype, Base.prototype);

class NodeVector {
  constructor(node, offset) { this._n = node; this._a = node._a; this._o = offset; }
  _at(i) { const n = this._n; if ((n._state & DRIVEN) !== 0) n._pull(); return this._a[this._o + i]; }
  _put(i, v) { const n = this._n; if ((n._state & DRIVEN) !== 0) n._pull(); this._a[this._o + i] = v; n._touch(0, 0); }
  get x() { return this._at(0); }
  set x(v) { this._put(0, v); }
  get y() { return this._at(1); }
  set y(v) { this._put(1, v); }
  get z() { return this._at(2); }
  set z(v) { this._put(2, v); }
  set(x, y, z = this.z) { if ((this._n._state & DRIVEN) !== 0) this._n._pull(); const a = this._a, o = this._o; a[o] = x; a[o + 1] = y; a[o + 2] = z; this._n._touch(0, 0); return this; }
  copy(v) { return this.set(v.x, v.y, v.z); }
  clone() { return new Vector3(this.x, this.y, this.z); }
}
like(NodeVector, Vector3);

// three.js'in Euler ve Quaternion'u kendi `_x` alanlarını okuyup sonunda _onChangeCallback çağırır. Burada alanlar parçayı gösterir;
// yazılan taraf esastır, öteki okunana kadar hesaplanmaz.
function order(name) { const i = ORDERS.indexOf(name); if (i < 0) throw Error('unknown Euler order: ' + name); return i; }
class NodeEuler {
  constructor(node) { this._n = node; }
  _at(i) { const n = this._n; if ((n._state & DRIVEN) !== 0) n._pull(); if ((n._state & (ANGLES | STALE)) === STALE) n._syncEuler(); return n._a[n._o + EULER + i]; }
  _put(i, v) { const n = this._n; if ((n._state & DRIVEN) !== 0) n._pull(); if ((n._state & (ANGLES | STALE)) === STALE) n._syncEuler(); n._a[n._o + EULER + i] = v; }
  get x() { return this._at(0); }
  set x(v) { this._put(0, v); this._n._touch(ANGLES | STALE, 0); }
  get y() { return this._at(1); }
  set y(v) { this._put(1, v); this._n._touch(ANGLES | STALE, 0); }
  get z() { return this._at(2); }
  set z(v) { this._put(2, v); this._n._touch(ANGLES | STALE, 0); }
  get _x() { return this._at(0); }
  set _x(v) { this._put(0, v); }
  get _y() { return this._at(1); }
  set _y(v) { this._put(1, v); }
  get _z() { return this._at(2); }
  set _z(v) { this._put(2, v); }
  get _order() { return ORDERS[this._n._order]; }
  set _order(v) { this._at(0); this._n._order = order(v); }   // bayat açılar önce eski sırayla hesaplanır
  set(x, y, z, o3) {
    const n = this._n, a = n._a, o = n._o + EULER; if ((n._state & DRIVEN) !== 0) n._pull(); a[o] = x; a[o + 1] = y; a[o + 2] = z; if (o3 !== undefined) n._order = order(o3);
    n._touch(ANGLES | STALE, 0); return this;
  }
  copy(e) { return this.set(e._x, e._y, e._z, e._order); }
  clone() { return new Euler(this._x, this._y, this._z, this._order); }
  _onChangeCallback() { this._n._touch(ANGLES | STALE, 0); }
}
like(NodeEuler, Euler); NodeEuler.prototype.isEuler = true;

class NodeLayers extends Layers {
  constructor(node) { super(); this._n = node; }
  get mask() { return this._mask; }
  set mask(v) { this._mask = v; this._n?._bridge?.layered.add(this._n); }
}

class NodeQuaternion {
  constructor(node) { this._n = node; }
  _at(i) { const n = this._n; if ((n._state & DRIVEN) !== 0) n._pull(); if ((n._state & (ANGLES | STALE)) === (ANGLES | STALE)) n._syncQuaternion(); return n._a[n._o + QUAT + i]; }
  _put(i, v) { const n = this._n; if ((n._state & DRIVEN) !== 0) n._pull(); if ((n._state & (ANGLES | STALE)) === (ANGLES | STALE)) n._syncQuaternion(); n._a[n._o + QUAT + i] = v; }
  get _x() { return this._at(0); }
  set _x(v) { this._put(0, v); }
  get _y() { return this._at(1); }
  set _y(v) { this._put(1, v); }
  get _z() { return this._at(2); }
  set _z(v) { this._put(2, v); }
  get _w() { return this._at(3); }
  set _w(v) { this._put(3, v); }
  set(x, y, z, w) { const n = this._n, a = n._a, o = n._o + QUAT; if ((n._state & DRIVEN) !== 0) n._pull(); a[o] = x; a[o + 1] = y; a[o + 2] = z; a[o + 3] = w; this._onChangeCallback(); return this; }
  copy(q) { return this.set(q.x, q.y, q.z, q.w); }
  clone() { return new Quaternion(this._x, this._y, this._z, this._w); }
  _onChangeCallback() { this._n._touch(STALE, ANGLES); }
}
like(NodeQuaternion, Quaternion); NodeQuaternion.prototype.isQuaternion = true;

const euler = new Euler(), quaternion = new Quaternion(), matrix = new Matrix4();
const added = { type: 'added' }, removed = { type: 'removed' }, childadded = { type: 'childadded', child: null }, childremoved = { type: 'childremoved', child: null };

export class Object3D extends EventDispatcher {
  constructor() {
    super();
    if (used === CHUNK) { chunk = new Float64Array(CHUNK * STRIDE); used = 0; }
    const a = this._a = chunk, o = this._o = used++ * STRIDE;
    a[o + SCALE] = a[o + SCALE + 1] = a[o + SCALE + 2] = a[o + QUAT + 3] = 1;
    // Sık dokunulan alanlar başta: nesne başına tek önbellek satırı.
    this._state = 0; this._bridge = null; this._id = -1; this._order = 0; this._rotation = null; this._position = null; this._quaternion = null; this._scale = null;
    this._flags = VISIBLE; this.parent = null; this._c = null; this.id = nextId++; this.name = '';
    this._matrix = null; this._world = null; this._up = null; this._userData = null; this._animations = null; this._uuid = null; this._layers = null;
    this._driver = null; this._seen = 0; this._slot = null; this._joint = null;   // _driver: bu düğümü oynatan karıştırıcı (animation.js); _joint: kemiği olduğu iskelet kayıtları (bridge.js)
  }
  get position() { return this._position ??= new NodeVector(this, this._o); }
  get scale() { return this._scale ??= new NodeVector(this, this._o + SCALE); }
  get rotation() { return this._rotation ??= new NodeEuler(this); }
  get quaternion() { return this._quaternion ??= new NodeQuaternion(this); }
  get children() { return this._c ??= []; }
  get up() { return this._up ??= Object3D.DEFAULT_UP.clone(); }
  set up(v) { this._up = v; }
  get animations() { return this._animations ??= []; }
  set animations(v) { this._animations = v; }
  get userData() { return this._userData ??= {}; }
  set userData(v) { this._userData = v; }
  get uuid() { return this._uuid ??= generateUUID(); }
  set uuid(v) { this._uuid = v; }
  get layers() { return this._layers ??= new NodeLayers(this); }
  get visible() { return (this._flags & VISIBLE) !== 0; }
  set visible(v) { this._flag(VISIBLE, v); }
  get castShadow() { return (this._flags & CAST) !== 0; }
  set castShadow(v) { this._flag(CAST, v); }
  get receiveShadow() { return (this._flags & RECEIVE) !== 0; }
  set receiveShadow(v) { this._flag(RECEIVE, v); }

  _flag(bit, on) { const f = on ? this._flags | bit : this._flags & ~bit; if (f !== this._flags) { this._flags = f; this._bridge?.flags.push(this); } }
  _touch(set, clear) { const s = this._state; this._state = s & ~(clear | MATRIX) | set | DIRTY; if ((s & DIRTY) === 0 && this._bridge !== null) this._bridge.moved.push(this); }
  /** Karıştırıcının değerleri wasm'dadır; yalnız okunan ya da elle yazılan düğüm onları çeker. */
  _pull() { if (this._seen !== this._driver.epoch) this._driver.read(this); }
  /** `read` için: sürülen dördey yazıldı, açılar eskidi. */
  _turned() { this._state = this._state & ~(ANGLES | MATRIX) | STALE; }
  _posed() { this._state &= ~MATRIX; }
  _syncEuler() {
    const a = this._a, o = this._o; this._state &= ~STALE; quaternion.set(a[o + QUAT], a[o + QUAT + 1], a[o + QUAT + 2], a[o + QUAT + 3]);
    euler.setFromQuaternion(quaternion, ORDERS[this._order]); a[o + EULER] = euler._x; a[o + EULER + 1] = euler._y; a[o + EULER + 2] = euler._z;
  }
  _syncQuaternion() {
    const a = this._a, o = this._o; this._state &= ~STALE; euler.set(a[o + EULER], a[o + EULER + 1], a[o + EULER + 2], ORDERS[this._order]);
    quaternion.setFromEuler(euler); a[o + QUAT] = quaternion._x; a[o + QUAT + 1] = quaternion._y; a[o + QUAT + 2] = quaternion._z; a[o + QUAT + 3] = quaternion._w;
  }

  // Elle yazılmış matris, dönüşüme dokunulana kadar korunur.
  get matrix() { if (this._driver !== null) this._pull(); if (this._matrix === null) this.updateMatrix(); else if ((this._state & (MATRIX | MANUAL)) === 0) this.updateMatrix(); return this._matrix; }
  updateMatrix() { (this._matrix ??= new Matrix4()).compose(this.position, this.quaternion, this.scale); this._state |= MATRIX; this._matrixChanged(); }
  get matrixAutoUpdate() { return (this._state & MANUAL) === 0; }
  set matrixAutoUpdate(v) { if (v === this.matrixAutoUpdate) return; if (!v) this.matrix; this._state ^= MANUAL; this._touch(0, 0); if (this._driver !== null) this._bridge?.link(this._driver); }
  /** matrixAutoUpdate = false iken `matrix`'e yazılanı çizime yollar; three.js'teki gibi bu çağrılardan biri gerekir. */
  _matrixChanged() { if ((this._state & MANUAL) !== 0) this._touch(0, 0); }
  get matrixWorldNeedsUpdate() { return false; }
  set matrixWorldNeedsUpdate(v) { if (v) this._matrixChanged(); }
  updateMatrixWorld() { this._matrixChanged(); }
  updateWorldMatrix() { this._matrixChanged(); }
  /** Her okumada günceldir; three.js'teki gibi önce updateMatrixWorld çağırmak gerekmez. */
  get matrixWorld() {
    const m = this._world ??= new Matrix4(); if (this.matrixAutoUpdate) m.compose(this.position, this.quaternion, this.scale); else m.copy(this._matrix);
    return this.parent === null ? m : m.premultiply(this.parent.matrixWorld);
  }
  applyMatrix4(m) { matrix.multiplyMatrices(m, this.matrix).decompose(this.position, this.quaternion, this.scale); if (!this.matrixAutoUpdate) this._matrix.copy(matrix); }
  /** Sahne kökü olabilecek bir düğümün kendi dönüşümü var mı? */
  _placed() { const e = matrix.copy(this.matrix).elements; return e.some((v, i) => v !== (i % 5 === 0 ? 1 : 0)); }

  add(object) {
    if (arguments.length > 1) { for (const o of arguments) this.add(o); return this; }
    if (!object?.isObject3D) { console.error('rustgen: add() expects an Object3D', object); return this; }
    for (let p = this; p !== null; p = p.parent) if (p === object) { console.error('rustgen: an object cannot be added below itself', object); return this; }
    if (object.parent !== null) object.parent.remove(object); if (object._bridge?.scene === object) object._bridge.retire();   // önce kendi başına çizilmiş kök
    object.parent = this; this.children.push(object); this._moved(object);
    object.dispatchEvent(added); childadded.child = object; this.dispatchEvent(childadded); childadded.child = null;
    return this;
  }
  _moved(child) { const from = child._bridge, to = this._bridge; if (from !== null) from.tree.push(child); if (to !== null && to !== from) to.tree.push(child); }
  /** Ağaç, olaylar başlamadan önce tutarlı hale gelir. */
  _drop(children) {
    for (const c of children) { c.parent = null; c._bridge?.tree.push(c); }
    for (const c of children) { c.dispatchEvent(removed); childremoved.child = c; this.dispatchEvent(childremoved); childremoved.child = null; }
  }
  remove(object) {
    const c = this._c; if (c === null) return this;
    if (arguments.length > 1) {   // tek geçiş: tek tek splice, büyük dizide nesne başına O(n) kaydırır
      const out = new Set(arguments), gone = []; let k = 0; for (const o of c) if (out.has(o)) gone.push(o); else c[k++] = o; c.length = k; this._drop(gone); return this;
    }
    const i = c.indexOf(object); if (i >= 0) this._drop(c.splice(i, 1)); return this;
  }
  removeFromParent() { this.parent?.remove(this); return this; }
  clear() { if (this._c !== null) this._drop(this._c.splice(0)); return this; }
  attach(object) {
    const m = new Matrix4().copy(this.matrixWorld).invert(); if (object.parent !== null) m.multiply(object.parent.matrixWorld);
    object.applyMatrix4(m); return this.add(object);
  }
  clone(recursive) { return new this.constructor().copy(this, recursive); }
  copy(source, recursive = true) {
    if (source._driver !== null) source._pull(); if (this._driver !== null) this._pull();
    this.name = source.name; this._up = source._up === null ? null : source._up.clone();
    this._a.set(source._a.subarray(source._o, source._o + STRIDE), this._o); this._order = source._order; this._matrix = source._matrix === null ? null : source._matrix.clone();
    this._touch(source._state & (ANGLES | STALE | MANUAL), ANGLES | STALE | MANUAL); if (this._matrix !== null) this._state |= source._state & MATRIX;
    this.visible = source.visible; this.castShadow = source.castShadow; this.receiveShadow = source.receiveShadow;
    if (source._layers !== null || this._layers !== null) this.layers.mask = source._layers === null ? 1 : source._layers.mask;
    this._animations = source._animations === null ? null : source._animations.slice();
    this._userData = source._userData === null ? null : JSON.parse(JSON.stringify(source._userData)); if (source.frustumCulled !== this.frustumCulled) this.frustumCulled = source.frustumCulled;
    if (recursive) for (const c of source.children) this.add(c.clone());
    return this;
  }
}
Object3D.DEFAULT_UP = new Vector3(0, 1, 0);
Object3D.prototype.isObject3D = true; Object3D.prototype.type = 'Object3D'; Object3D.prototype.frustumCulled = true;
for (const name of ['applyQuaternion', 'setRotationFromAxisAngle', 'setRotationFromEuler', 'setRotationFromMatrix', 'setRotationFromQuaternion', 'rotateOnAxis', 'rotateOnWorldAxis',
  'rotateX', 'rotateY', 'rotateZ', 'translateOnAxis', 'translateX', 'translateY', 'translateZ', 'localToWorld', 'worldToLocal', 'lookAt', 'getObjectById', 'getObjectByName', 'getObjectByProperty', 'getObjectsByProperty',
  'getWorldPosition', 'getWorldQuaternion', 'getWorldScale', 'getWorldDirection', 'raycast', 'traverse', 'traverseVisible', 'traverseAncestors']) Object3D.prototype[name] = ThreeObject3D.prototype[name];
unsupported(Object3D, { renderOrder: 0, onBeforeRender: undefined, onAfterRender: undefined, customDepthMaterial: undefined, customDistanceMaterial: undefined, pivot: null });
