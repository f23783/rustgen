// İskeletli mesh. Kemik matrisleri GPU'da hesaplanır; buradaki `boneMatrices` yalnız ışın testi ve sınır hesabı istenirse dolar.
import { Object3D } from './node.js';
import { Mesh } from './objects.js';
import { warn } from './warn.js';
import { AttachedBindMode } from '../three/constants.js';
import { Matrix4 } from '../three/math/Matrix4.js';
import { Vector4 } from '../three/math/Vector4.js';
import { Skeleton as ThreeSkeleton } from '../three/objects/Skeleton.js';
import { SkinnedMesh as ThreeSkinnedMesh } from '../three/objects/SkinnedMesh.js';

export class Bone extends Object3D {}
Bone.prototype.isBone = true; Bone.prototype.type = 'Bone';

export class Skeleton extends ThreeSkeleton {
  calculateInverses() { super.calculateInverses(); this._version = (this._version ?? 0) + 1; }
  init() { this._version ??= 0; super.init(); }
  /** Bağlama duruşuna döner. */
  pose() {
    const world = this.boneInverses.map(m => m.clone().invert()), m = new Matrix4();
    this.bones.forEach((bone, i) => { if (!bone) return; const p = this.bones.indexOf(bone.parent); if (bone.parent?.isBone) m.copy(p < 0 ? bone.parent.matrixWorld : world[p]).invert().multiply(world[i]); else m.copy(world[i]); m.decompose(bone.position, bone.quaternion, bone.scale); if (!bone.matrixAutoUpdate) { bone.matrix.copy(m); bone.updateMatrixWorld(); } });
  }
  clone() { return new Skeleton(this.bones, this.boneInverses); }
}

const base = new Vector4(), moved = new Vector4(), indices = new Vector4(), weights = new Vector4(), matrix = new Matrix4();
export class SkinnedMesh extends Mesh {
  constructor(geometry, material) { super(geometry, material); this._skeleton = undefined; this._skin = null; this._ready = false; this.bindMatrix = new Matrix4(); this.boundingBox = null; this.boundingSphere = null; }
  get skeleton() { return this._skeleton; }
  set skeleton(v) { this._skeleton = v; this._bridge?.rebind.push(this); }
  get bindMode() { return AttachedBindMode; }
  set bindMode(v) { if (v !== AttachedBindMode) warn('SkinnedMesh.bindMode yalnız AttachedBindMode olabilir'); }
  get bindMatrixInverse() { return new Matrix4().copy(this.matrixWorld).invert(); }
  bind(skeleton, bindMatrix) { if (bindMatrix === undefined) { skeleton.calculateInverses(); bindMatrix = this.matrixWorld; } this.bindMatrix.copy(bindMatrix); this.skeleton = skeleton; }
  pose() { this.skeleton.pose(); }
  copy(source, recursive) { super.copy(source, recursive); this.bindMatrix.copy(source.bindMatrix); this.skeleton = source.skeleton; this.boundingBox = source.boundingBox?.clone() ?? null; this.boundingSphere = source.boundingSphere?.clone() ?? null; return this; }
  /** Kemikler `work` süresince bir kez hesaplanır; köşe başına ağaç gezilmez. */
  _withPose(work) { this.skeleton.update(); this._inverse = this.bindMatrixInverse; this._ready = true; try { return work(); } finally { this._ready = false; } }
  applyBoneTransform(index, target) {
    if (!this._ready) return this._withPose(() => this.applyBoneTransform(index, target));
    const { skinIndex, skinWeight } = this.geometry.attributes, point = !target.isVector4; indices.fromBufferAttribute(skinIndex, index); weights.fromBufferAttribute(skinWeight, index);
    base.set(target.x, target.y, target.z, point ? 1 : target.w).applyMatrix4(this.bindMatrix); let x = 0, y = 0, z = 0;
    for (let i = 0; i < 4; i++) { const w = weights.getComponent(i); if (w === 0) continue; moved.copy(base).applyMatrix4(matrix.fromArray(this.skeleton.boneMatrices, indices.getComponent(i) * 16)); x += moved.x * w; y += moved.y * w; z += moved.z * w; }
    target.x = x; target.y = y; target.z = z; return target.applyMatrix4(this._inverse);
  }
}
Object.assign(SkinnedMesh.prototype, { isSkinnedMesh: true, type: 'SkinnedMesh' });
const three = ThreeSkinnedMesh.prototype; SkinnedMesh.prototype.normalizeSkinWeights = three.normalizeSkinWeights; SkinnedMesh.prototype.getVertexAttribute = three.getVertexAttribute;
for (const name of ['computeBoundingBox', 'computeBoundingSphere', 'raycast']) SkinnedMesh.prototype[name] = function (...args) { return this._ready ? three[name].apply(this, args) : this._withPose(() => three[name].apply(this, args)); };

/** three.js `SkeletonUtils` bunu içe aktarır; çizgiler henüz çizilmediği için kullanılamaz. */
export class SkeletonHelper { constructor() { throw Error('rustgen: SkeletonHelper desteklenmiyor'); } }
