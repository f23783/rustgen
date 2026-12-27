// Malzemeler. Her yazma malzemeyi kirli işaretler; değişmeyen malzeme karede gezilmez.
import { EventDispatcher } from '../three/core/EventDispatcher.js';
import { Color } from '../three/math/Color.js';
import { Vector2 } from '../three/math/Vector2.js';
import { generateUUID } from '../three/math/MathUtils.js';
import { BackSide, FrontSide, NormalBlending } from '../three/constants.js';
import { unsupported, warn } from './warn.js';

class MaterialColor extends Color {
  constructor(material, hex) { super(hex); this._m = material; }
  get r() { return this._r; }
  set r(v) { this._r = v; this._m?._touch(); }
  get g() { return this._g; }
  set g(v) { this._g = v; this._m?._touch(); }
  get b() { return this._b; }
  set b(v) { this._b = v; this._m?._touch(); }
  clone() { return new Color().copy(this); }
}
class MaterialVector extends Vector2 {
  constructor(material, x, y) { super(x, y); this._m = material; }
  get x() { return this._x; }
  set x(v) { this._x = v; this._m?._touch(); }
  get y() { return this._y; }
  set y(v) { this._y = v; this._m?._touch(); }
  clone() { return new Vector2(this.x, this.y); }
}

function tracked(Class, names) {
  for (const name of names) { const key = '_' + name; Object.defineProperty(Class.prototype, name, { configurable: true, get() { return this[key]; }, set(v) { if (v !== this[key]) { this[key] = v; this._touch(); } } }); }
}
// Yerine yazılmak yerine içine kopyalanır: mesh.material.color = new Color(...) da çalışsın.
function owned(Class, names) { for (const name of names) { const key = '_' + name; Object.defineProperty(Class.prototype, name, { configurable: true, get() { return this[key]; }, set(v) { this[key].copy(v); } }); } }

let nextId = 0;
export class Material extends EventDispatcher {
  constructor() {
    super(); this._homes = []; this.id = nextId++; this.name = ''; this.uuid = generateUUID(); this.userData = {}; this.version = 0; this._merged = null;
    this._side = FrontSide; this._opacity = 1; this._transparent = false; this._alphaTest = 0; this._vertexColors = false; this._depthWrite = true;
  }
  _touch() { for (const ref of this._homes) { const h = ref.deref(); if (h !== undefined && !h.dirty) { h.dirty = true; h.bridge.materials.push(h); } } }
  set needsUpdate(v) { if (v === true) { this.version++; this._touch(); } }
  setValues(values) {
    if (values !== undefined) for (const [key, v] of Object.entries(values)) {
      if (v === undefined) { warn(`${this.type}: '${key}' was given as undefined`); continue; }
      const old = this[key]; if (old === undefined) { warn(`${this.type} has no '${key}'`); continue; }
      if (old?.isColor) old.set(v); else this[key] = v;
    }
  }
  dispose() { this.dispatchEvent({ type: 'dispose' }); }
  clone() { return new this.constructor().copy(this); }
  copy(source) {
    this.name = source.name; this.userData = JSON.parse(JSON.stringify(source.userData));
    for (const key of this._copied) this[key] = source[key];
    if (source._unsupported !== undefined) this._unsupported = { ...source._unsupported };
    return this;
  }
  /** Çiziciye giden biçim: yüz, saydamlık ve bayraklar. */
  _bits() {
    if (this._side === BackSide) warn('BackSide is not supported, both sides are drawn');
    if (this._transparent && this._alphaTest > 0) warn('transparent and alphaTest are not supported together, only alphaTest is applied');
    if (!this._depthWrite && !this._transparent) warn('depthWrite = false only affects transparent materials');
    return (this.isMeshBasicMaterial ? 1 : 0) | (this._side === FrontSide ? 0 : 2) | (this._alphaTest > 0 ? 4 : this._transparent ? 8 : 0) | (this._vertexColors ? 16 : 0) | (this._flatShading ? 32 : 0);
  }
}
Material.prototype.isMaterial = true; Material.prototype.type = 'Material';
const base = ['side', 'opacity', 'transparent', 'alphaTest', 'vertexColors', 'depthWrite'];
Material.prototype._copied = base; tracked(Material, base);
unsupported(Material, { blending: NormalBlending, visible: true, depthTest: true, colorWrite: true, alphaHash: false, alphaToCoverage: false, premultipliedAlpha: false, polygonOffset: false, polygonOffsetFactor: 0, polygonOffsetUnits: 0,
  dithering: false, toneMapped: true, clippingPlanes: null, clipShadows: false, shadowSide: null, stencilWrite: false, precision: null, forceSinglePass: false,
  wireframe: false, fog: true, alphaMap: null, envMap: null, envMapIntensity: 1, lightMap: null, lightMapIntensity: 1 });

export class MeshBasicMaterial extends Material {
  constructor(values) { super(); this._color = new MaterialColor(this, 0xffffff); this._map = null; this.setValues(values); }
}
MeshBasicMaterial.prototype.isMeshBasicMaterial = true; MeshBasicMaterial.prototype.type = 'MeshBasicMaterial'; MeshBasicMaterial.prototype._copied = [...base, 'color', 'map'];
tracked(MeshBasicMaterial, ['map']); owned(MeshBasicMaterial, ['color']);
unsupported(MeshBasicMaterial, { aoMap: null, aoMapIntensity: 1, specularMap: null, reflectivity: 1 });

export class MeshStandardMaterial extends Material {
  constructor(values) {
    super(); this._color = new MaterialColor(this, 0xffffff); this._emissive = new MaterialColor(this, 0); this._normalScale = new MaterialVector(this, 1, 1);
    this._roughness = 1; this._metalness = 0; this._emissiveIntensity = 1; this._aoMapIntensity = 1; this._flatShading = false;
    this._map = this._roughnessMap = this._metalnessMap = this._normalMap = this._aoMap = this._emissiveMap = null; this.setValues(values);
  }
}
const scalar = ['roughness', 'metalness', 'emissiveIntensity', 'aoMapIntensity', 'flatShading', 'map', 'roughnessMap', 'metalnessMap', 'normalMap', 'aoMap', 'emissiveMap'];
MeshStandardMaterial.prototype.isMeshStandardMaterial = true; MeshStandardMaterial.prototype.type = 'MeshStandardMaterial';
MeshStandardMaterial.prototype._copied = [...base, 'color', 'emissive', 'normalScale', ...scalar];
tracked(MeshStandardMaterial, scalar); owned(MeshStandardMaterial, ['color', 'emissive', 'normalScale']);
unsupported(MeshStandardMaterial, { bumpMap: null, bumpScale: 1, displacementMap: null, displacementScale: 1, displacementBias: 0, normalMapType: 0 });
