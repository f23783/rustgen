import { Object3D, Object3DEventMap } from './node.js';
import { Material } from './materials.js';
import { BufferGeometry } from '../three/core/BufferGeometry.js';
import { Intersection, Raycaster } from '../three/core/Raycaster.js';
import { Color, ColorRepresentation } from '../three/math/Color.js';
import { Euler } from '../three/math/Euler.js';
import { Frustum } from '../three/math/Frustum.js';
import { Matrix4 } from '../three/math/Matrix4.js';
import { Vector2 } from '../three/math/Vector2.js';
import { Vector3 } from '../three/math/Vector3.js';
import { Vector4 } from '../three/math/Vector4.js';
import { Texture } from '../three/textures/Texture.js';

export class Group<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {
  readonly isGroup: true;
}

/** One material per mesh. Meshes that share a geometry and a material are gathered into a single draw automatically. */
export class Mesh<TGeometry extends BufferGeometry = BufferGeometry, TMaterial extends Material = Material, TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {
  constructor(geometry?: TGeometry, material?: TMaterial);
  readonly isMesh: true;
  geometry: TGeometry;
  material: TMaterial;
  morphTargetDictionary: { [name: string]: number } | undefined;
  morphTargetInfluences: number[] | undefined;
  updateMorphTargets(): void;
  getVertexPosition(index: number, target: Vector3): Vector3;
  getVertexAttribute<TVector extends Vector2 | Vector3 | Vector4>(name: string, index: number, target: TVector): TVector;
  intersectsFrustum(frustum: Frustum): boolean;
  raycast(raycaster: Raycaster, intersects: Intersection[]): void;
  copy(source: Mesh, recursive?: boolean): this;
}

export class Scene<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {
  constructor();
  readonly isScene: true;
  /** `null` is black; the canvas cannot be transparent. */
  background: Color | Texture | null;
  backgroundBlurriness: number;
  backgroundIntensity: number;
  backgroundRotation: Euler;
  environment: Texture | null;
  environmentIntensity: number;
  environmentRotation: Euler;
  /** @deprecated Has no effect in rustgen. */
  fog: unknown;
  /** @deprecated Has no effect in rustgen. */
  overrideMaterial: Material | null;
  copy(source: Scene, recursive?: boolean): this;
}

export class PerspectiveCamera extends Object3D {
  constructor(fov?: number, aspect?: number, near?: number, far?: number);
  readonly isCamera: true;
  readonly isPerspectiveCamera: true;
  fov: number;
  aspect: number;
  near: number;
  far: number;
  zoom: number;
  readonly matrixWorldInverse: Matrix4;
  readonly projectionMatrix: Matrix4;
  readonly projectionMatrixInverse: Matrix4;
  /** @deprecated Has no effect in rustgen. */
  view: unknown;
  /** @deprecated Has no effect in rustgen. */
  filmOffset: number;
  getEffectiveFOV(): number;
  /** For three.js compatibility; the projection is computed from the fields every frame anyway. */
  updateProjectionMatrix(): void;
  copy(source: PerspectiveCamera, recursive?: boolean): this;
}
/** Perspective is the only kind of camera. */
export type Camera = PerspectiveCamera;

declare class Light extends Object3D {
  constructor(color?: ColorRepresentation, intensity?: number);
  readonly isLight: true;
  color: Color;
  intensity: number;
  copy(source: Light, recursive?: boolean): this;
  dispose(): void;
}
export type { Light };

export class AmbientLight extends Light {
  readonly isAmbientLight: true;
}

export interface LightShadow<TCamera = unknown> {
  readonly type: string;
  camera: TCamera;
  /** Must be square; the width is used. */
  mapSize: Vector2;
  bias: number;
  normalBias: number;
  radius: number;
  intensity: number;
  /** @deprecated Not needed: the map is drawn only when the scene changes anyway. */
  autoUpdate: boolean;
  /** @deprecated Not needed: the map is drawn only when the scene changes anyway. */
  needsUpdate: boolean;
  copy(source: LightShadow<TCamera>): this;
}
export interface PointLightShadowCamera {
  near: number;
  far: number;
  updateProjectionMatrix(): void;
}
export interface DirectionalLightShadowCamera extends PointLightShadowCamera {
  left: number;
  right: number;
  top: number;
  bottom: number;
  zoom: number;
}

export class DirectionalLight extends Light {
  readonly isDirectionalLight: true;
  target: Object3D;
  shadow: LightShadow<DirectionalLightShadowCamera>;
  copy(source: DirectionalLight, recursive?: boolean): this;
}

export class PointLight extends Light {
  constructor(color?: ColorRepresentation, intensity?: number, distance?: number, decay?: number);
  readonly isPointLight: true;
  distance: number;
  decay: number;
  power: number;
  shadow: LightShadow<PointLightShadowCamera>;
  copy(source: PointLight, recursive?: boolean): this;
}
