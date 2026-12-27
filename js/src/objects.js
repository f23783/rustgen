import { Object3D } from './node.js';
import { MeshBasicMaterial } from './materials.js';
import { unsupported } from './warn.js';
import { BufferGeometry } from '../three/core/BufferGeometry.js';
import { Mesh as ThreeMesh } from '../three/objects/Mesh.js';
import { Color } from '../three/math/Color.js';
import { Euler } from '../three/math/Euler.js';
import { Matrix4 } from '../three/math/Matrix4.js';
import { Quaternion } from '../three/math/Quaternion.js';
import { Vector2 } from '../three/math/Vector2.js';
import { Vector3 } from '../three/math/Vector3.js';

const position = new Vector3(), rotation = new Quaternion(), scale = new Vector3();

export class Group extends Object3D {}
Group.prototype.isGroup = true; Group.prototype.type = 'Group';

export class Mesh extends Object3D {
  constructor(geometry = new BufferGeometry(), material = new MeshBasicMaterial()) { super(); this._geometry = shape(geometry); this._material = check(material); this._used = null; this._shown = true; this.updateMorphTargets(); }
  get geometry() { return this._geometry; }
  set geometry(v) { if (v !== this._geometry) { this._geometry = shape(v); this._bridge?.meshes.push(this); } }
  get material() { return this._material; }
  set material(v) { if (v !== this._material) { this._material = check(v); this._bridge?.meshes.push(this); } }
  /** Düz dizi, three.js'teki gibi: yazılanı köprü her karede son gönderilenle karşılaştırır (`_sent`). */
  get morphTargetInfluences() { return this._influences; }
  set morphTargetInfluences(v) { this._influences = v; this._bridge?.morphs.add(this); }
  /** Yüklenmiş geometri, hedefleri saymak için JS'e kopyalanmaz. */
  updateMorphTargets() {
    const g = this._geometry; if (g._data === undefined || g._opened) { ThreeMesh.prototype.updateMorphTargets.call(this); return; }
    const n = g._data.morph_count(); if (n > 0) { this.morphTargetInfluences = Array(n).fill(0); this.morphTargetDictionary = Object.fromEntries(this._influences.map((_, i) => [i, i])); }
  }
  copy(source, recursive) {
    super.copy(source, recursive); this.geometry = source.geometry; this.material = source.material;
    if (source._influences !== undefined || this._influences !== undefined) { this.morphTargetInfluences = source._influences?.slice(); this.morphTargetDictionary = source.morphTargetDictionary && { ...source.morphTargetDictionary }; } return this;
  }
}
function shape(geometry) { if (!geometry?.isBufferGeometry) throw TypeError('rustgen: Mesh bir BufferGeometry bekler'); return geometry; }
function check(material) { if (!material?.isMeshBasicMaterial && !material?.isMeshStandardMaterial) throw TypeError(Array.isArray(material) ? 'rustgen: mesh başına tek malzeme desteklenir' : 'rustgen: Mesh, MeshStandardMaterial ya da MeshBasicMaterial bekler'); return material; }
Mesh.prototype.isMesh = true; Mesh.prototype.type = 'Mesh';
Object.assign(Mesh.prototype, { _influences: undefined, _sent: null, morphTargetDictionary: undefined });   // yalnız morph'lu mesh'te nesneye yazılır; her mesh'i büyütmek 50 bin nesnede ölçülür
for (const name of ['raycast', '_computeIntersections', 'getVertexPosition', 'getVertexAttribute', 'intersectsFrustum']) Mesh.prototype[name] = ThreeMesh.prototype[name];

export class Scene extends Object3D {
  constructor() {
    super(); this.background = null; this.backgroundBlurriness = 0; this.backgroundIntensity = 1; this.backgroundRotation = new Euler();
    this.environment = null; this.environmentIntensity = 1; this.environmentRotation = new Euler();
  }
  copy(source, recursive) {
    super.copy(source, recursive); this.background = source.background?.clone() ?? null; this.environment = source.environment?.clone() ?? null;
    for (const k of ['backgroundBlurriness', 'backgroundIntensity', 'environmentIntensity']) this[k] = source[k];
    this.backgroundRotation.copy(source.backgroundRotation); this.environmentRotation.copy(source.environmentRotation); return this;
  }
}
Scene.prototype.isScene = true; Scene.prototype.type = 'Scene'; unsupported(Scene, { fog: null, overrideMaterial: null });

export class PerspectiveCamera extends Object3D {
  constructor(fov = 50, aspect = 1, near = .1, far = 2000) { super(); this.fov = fov; this.aspect = aspect; this.near = near; this.far = far; this.zoom = 1; this._projection = new Matrix4(); this._inverse = new Matrix4(); }
  getEffectiveFOV() { return 360 / Math.PI * Math.atan(Math.tan(Math.PI / 360 * this.fov) / this.zoom); }
  get projectionMatrix() { const y = this.near * Math.tan(Math.PI / 360 * this.fov) / this.zoom, x = y * this.aspect; return this._projection.makePerspective(-x, x, y, -y, this.near, this.far, 2001); }
  get projectionMatrixInverse() { return this._inverse.copy(this.projectionMatrix).invert(); }
  /** three.js gibi ölçeksiz. */
  get matrixWorldInverse() { this.matrixWorld.decompose(position, rotation, scale); return (this._view ??= new Matrix4()).compose(position, rotation, scale.set(1, 1, 1)).invert(); }
  /** three.js uyumu için: izdüşüm zaten her karede alanlardan hesaplanır. */
  updateProjectionMatrix() {}
  getWorldDirection(target) { return super.getWorldDirection(target).negate(); }
  copy(source, recursive) { super.copy(source, recursive); for (const k of ['fov', 'aspect', 'near', 'far', 'zoom']) this[k] = source[k]; return this; }
}
Object.assign(PerspectiveCamera.prototype, { isCamera: true, isPerspectiveCamera: true, type: 'PerspectiveCamera' }); unsupported(PerspectiveCamera, { view: null, filmOffset: 0 });

class Light extends Object3D {
  constructor(color = 0xffffff, intensity = 1) { super(); this.color = new Color(color); this.intensity = intensity; }
  copy(source, recursive) { super.copy(source, recursive); this.color.copy(source.color); this.intensity = source.intensity; return this; }
  dispose() {}
}
Light.prototype.isLight = true; Light.prototype.type = 'Light';
export class AmbientLight extends Light {}
AmbientLight.prototype.isAmbientLight = true; AmbientLight.prototype.type = 'AmbientLight';

class LightShadow {
  constructor(camera) { this.camera = camera; this.mapSize = new Vector2(512, 512); this.bias = 0; this.normalBias = 0; this.radius = 1; this.intensity = 1; }
  copy(s) { this.mapSize.copy(s.mapSize); for (const k of ['bias', 'normalBias', 'radius', 'intensity']) this[k] = s[k]; Object.assign(this.camera, s.camera); return this; }
}
LightShadow.prototype.type = 'LightShadow'; unsupported(LightShadow, { autoUpdate: true, needsUpdate: false });   // harita zaten yalnız değişince çizilir
const box = () => ({ left: -5, right: 5, top: 5, bottom: -5, near: .5, far: 500, zoom: 1, updateProjectionMatrix() {} });

export class DirectionalLight extends Light {
  constructor(color, intensity) { super(color, intensity); this.position.set(0, 1, 0); this.target = new Object3D(); this.shadow = new LightShadow(box()); }
  copy(source, recursive) { super.copy(source, recursive); this.target = source.target.clone(); this.shadow.copy(source.shadow); return this; }
}
DirectionalLight.prototype.isDirectionalLight = true; DirectionalLight.prototype.type = 'DirectionalLight';
export class PointLight extends Light {
  constructor(color, intensity, distance = 0, decay = 2) { super(color, intensity); this.distance = distance; this.decay = decay; this.shadow = new LightShadow({ near: .5, far: 500, updateProjectionMatrix() {} }); }
  get power() { return this.intensity * 4 * Math.PI; }
  set power(v) { this.intensity = v / (4 * Math.PI); }
  copy(source, recursive) { super.copy(source, recursive); this.distance = source.distance; this.decay = source.decay; this.shadow.copy(source.shadow); return this; }
}
PointLight.prototype.isPointLight = true; PointLight.prototype.type = 'PointLight';
