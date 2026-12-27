// Object3D. The members and their meaning are three.js's; those marked @deprecated can be read and written but do not affect drawing.
import { AnimationClip } from '../three/animation/AnimationClip.js';
import { EventDispatcher } from '../three/core/EventDispatcher.js';
import { Layers } from '../three/core/Layers.js';
import { Intersection, Raycaster } from '../three/core/Raycaster.js';
import { Euler } from '../three/math/Euler.js';
import { Matrix4 } from '../three/math/Matrix4.js';
import { Quaternion } from '../three/math/Quaternion.js';
import { Vector3 } from '../three/math/Vector3.js';

export interface Object3DEventMap {
  added: {};
  removed: {};
  childadded: { child: Object3D };
  childremoved: { child: Object3D };
  dispose: {};
}

export class Object3D<TEventMap extends Object3DEventMap = Object3DEventMap> extends EventDispatcher<TEventMap> {
  constructor();
  readonly isObject3D: true;
  readonly id: number;
  uuid: string;
  name: string;
  readonly type: string;
  parent: Object3D | null;
  /** Change it only with `add`, `remove`, `attach` and `clear`. */
  readonly children: Object3D[];
  up: Vector3;
  readonly position: Vector3;
  readonly rotation: Euler;
  readonly quaternion: Quaternion;
  readonly scale: Vector3;
  /** Local matrix; up to date whenever it is read. */
  readonly matrix: Matrix4;
  /** Up to date on every read; no `updateMatrixWorld` needed first. */
  readonly matrixWorld: Matrix4;
  matrixAutoUpdate: boolean;
  matrixWorldNeedsUpdate: boolean;
  readonly layers: Layers;
  visible: boolean;
  castShadow: boolean;
  receiveShadow: boolean;
  frustumCulled: boolean;
  animations: AnimationClip[];
  userData: Record<string, any>;
  /** @deprecated Has no effect in rustgen. */
  renderOrder: number;
  /** @deprecated Has no effect in rustgen. */
  pivot: Vector3 | null;
  /** @deprecated rustgen does not call it. */
  onBeforeRender: ((...args: any[]) => void) | undefined;
  /** @deprecated rustgen does not call it. */
  onAfterRender: ((...args: any[]) => void) | undefined;
  /** @deprecated Has no effect in rustgen. */
  customDepthMaterial: unknown;
  /** @deprecated Has no effect in rustgen. */
  customDistanceMaterial: unknown;

  static DEFAULT_UP: Vector3;

  applyMatrix4(matrix: Matrix4): void;
  applyQuaternion(q: Quaternion): this;
  setRotationFromAxisAngle(axis: Vector3, angle: number): void;
  setRotationFromEuler(euler: Euler): void;
  setRotationFromMatrix(m: Matrix4): void;
  setRotationFromQuaternion(q: Quaternion): void;
  rotateOnAxis(axis: Vector3, angle: number): this;
  rotateOnWorldAxis(axis: Vector3, angle: number): this;
  rotateX(angle: number): this;
  rotateY(angle: number): this;
  rotateZ(angle: number): this;
  translateOnAxis(axis: Vector3, distance: number): this;
  translateX(distance: number): this;
  translateY(distance: number): this;
  translateZ(distance: number): this;
  localToWorld(vector: Vector3): Vector3;
  worldToLocal(vector: Vector3): Vector3;
  lookAt(vector: Vector3): void;
  lookAt(x: number, y: number, z: number): void;
  add(...object: Object3D[]): this;
  /** Remove many objects in one call; removing them one by one is expensive in a large list. */
  remove(...object: Object3D[]): this;
  removeFromParent(): this;
  clear(): this;
  attach(object: Object3D): this;
  getObjectById(id: number): Object3D | undefined;
  getObjectByName(name: string): Object3D | undefined;
  getObjectByProperty(name: string, value: any): Object3D | undefined;
  getObjectsByProperty(name: string, value: any, result?: Object3D[]): Object3D[];
  getWorldPosition(target: Vector3): Vector3;
  getWorldQuaternion(target: Quaternion): Quaternion;
  getWorldScale(target: Vector3): Vector3;
  getWorldDirection(target: Vector3): Vector3;
  raycast(raycaster: Raycaster, intersects: Intersection[]): void;
  traverse(callback: (object: Object3D) => any): void;
  traverseVisible(callback: (object: Object3D) => any): void;
  traverseAncestors(callback: (object: Object3D) => any): void;
  updateMatrix(): void;
  updateMatrixWorld(force?: boolean): void;
  updateWorldMatrix(updateParents?: boolean, updateChildren?: boolean, force?: boolean): void;
  clone(recursive?: boolean): this;
  copy(source: Object3D, recursive?: boolean): this;
}
