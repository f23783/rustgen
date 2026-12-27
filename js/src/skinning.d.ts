import { Object3D, Object3DEventMap } from './node.js';
import { Material } from './materials.js';
import { Mesh } from './objects.js';
import { AttachedBindMode, BindMode } from '../three/constants.js';
import { BufferGeometry } from '../three/core/BufferGeometry.js';
import { Box3 } from '../three/math/Box3.js';
import { Matrix4, Matrix4Tuple } from '../three/math/Matrix4.js';
import { Sphere } from '../three/math/Sphere.js';
import { Vector3 } from '../three/math/Vector3.js';
import { Vector4 } from '../three/math/Vector4.js';
import { DataTexture } from '../three/textures/DataTexture.js';

export class Bone<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {
  readonly isBone: true;
}

export interface SkeletonJSON {
  metadata: { version: number; type: string; generator: string };
  bones: string[];
  boneInverses: Matrix4Tuple[];
  uuid: string;
}

export class Skeleton {
  constructor(bones?: Bone[], boneInverses?: Matrix4[]);
  uuid: string;
  bones: Bone[];
  boneInverses: Matrix4[];
  /** Yalnız `update()` çağrılınca dolar; çizim kemik matrislerini GPU'da hesaplar. */
  boneMatrices: Float32Array | null;
  /** @deprecated rustgen'de kullanılmaz. */
  previousBoneMatrices: Float32Array | null;
  /** @deprecated rustgen'de kullanılmaz. */
  boneTexture: DataTexture | null;
  /** @deprecated rustgen'de kullanılmaz. */
  previousBoneTexture: DataTexture | null;
  /** @deprecated rustgen'de kullanılmaz. */
  computeBoneTexture(): this;
  init(): void;
  calculateInverses(): void;
  pose(): void;
  update(): void;
  clone(): Skeleton;
  getBoneByName(name: string): Bone | undefined;
  dispose(): void;
  fromJSON(json: SkeletonJSON, bones: { [uuid: string]: Bone }): this;
  toJSON(): SkeletonJSON;
}

export class SkinnedMesh<TGeometry extends BufferGeometry = BufferGeometry, TMaterial extends Material = Material, TEventMap extends Object3DEventMap = Object3DEventMap> extends Mesh<TGeometry, TMaterial, TEventMap> {
  readonly isSkinnedMesh: true;
  skeleton: Skeleton;
  bindMatrix: Matrix4;
  readonly bindMatrixInverse: Matrix4;
  /** Yalnız `AttachedBindMode`. */
  get bindMode(): typeof AttachedBindMode;
  set bindMode(value: BindMode);
  boundingBox: Box3 | null;
  boundingSphere: Sphere | null;
  computeBoundingBox(): void;
  computeBoundingSphere(): void;
  bind(skeleton: Skeleton, bindMatrix?: Matrix4): void;
  copy(source: SkinnedMesh, recursive?: boolean): this;
  pose(): void;
  normalizeSkinWeights(): void;
  applyBoneTransform<TVector extends Vector3 | Vector4>(index: number, target: TVector): TVector;
}

/** @deprecated Desteklenmiyor: kurmak hata atar. */
export class SkeletonHelper {
  constructor(object?: Object3D);
}
