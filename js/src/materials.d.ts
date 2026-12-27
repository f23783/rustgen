// Materials. Properties marked @deprecated can be read and written but do not affect drawing; a non-default value logs a warning to the console once.
import { Blending, NormalMapTypes, Side } from '../three/constants.js';
import { EventDispatcher } from '../three/core/EventDispatcher.js';
import { Color, ColorRepresentation } from '../three/math/Color.js';
import { Vector2 } from '../three/math/Vector2.js';
import { Texture } from '../three/textures/Texture.js';

type Values<T> = { [K in keyof T]?: T[K] extends Color ? ColorRepresentation : T[K] };

export interface MaterialProperties {
  name: string;
  userData: Record<string, any>;
  /** `BackSide` is drawn double-sided. */
  side: Side;
  opacity: number;
  transparent: boolean;
  alphaTest: number;
  vertexColors: boolean;
  /** Affects only transparent materials; a transparent surface never writes depth. */
  depthWrite: boolean;
  /** @deprecated Has no effect in rustgen. */
  blending: Blending;
  /** @deprecated Has no effect in rustgen; use `mesh.visible`. */
  visible: boolean;
  /** @deprecated Has no effect in rustgen. */
  depthTest: boolean;
  /** @deprecated Has no effect in rustgen. */
  colorWrite: boolean;
  /** @deprecated Has no effect in rustgen. */
  alphaHash: boolean;
  /** @deprecated Has no effect in rustgen. */
  alphaToCoverage: boolean;
  /** @deprecated Has no effect in rustgen. */
  premultipliedAlpha: boolean;
  /** @deprecated Has no effect in rustgen. */
  polygonOffset: boolean;
  /** @deprecated Has no effect in rustgen. */
  polygonOffsetFactor: number;
  /** @deprecated Has no effect in rustgen. */
  polygonOffsetUnits: number;
  /** @deprecated Has no effect in rustgen. */
  dithering: boolean;
  /** @deprecated Has no effect in rustgen. */
  toneMapped: boolean;
  /** @deprecated Has no effect in rustgen. */
  clippingPlanes: unknown[] | null;
  /** @deprecated Has no effect in rustgen. */
  clipShadows: boolean;
  /** @deprecated Has no effect in rustgen. */
  shadowSide: Side | null;
  /** @deprecated Has no effect in rustgen. */
  stencilWrite: boolean;
  /** @deprecated Has no effect in rustgen. */
  precision: 'highp' | 'mediump' | 'lowp' | null;
  /** @deprecated Has no effect in rustgen. */
  forceSinglePass: boolean;
  /** @deprecated Has no effect in rustgen. */
  wireframe: boolean;
  /** @deprecated Has no effect in rustgen. */
  fog: boolean;
  /** @deprecated Has no effect in rustgen. */
  alphaMap: Texture | null;
  /** @deprecated Has no effect in rustgen; use `scene.environment`. */
  envMap: Texture | null;
  /** @deprecated Has no effect in rustgen; use `scene.environmentIntensity`. */
  envMapIntensity: number;
  /** @deprecated Has no effect in rustgen. */
  lightMap: Texture | null;
  /** @deprecated Has no effect in rustgen. */
  lightMapIntensity: number;
}
export type MaterialParameters = Values<MaterialProperties>;

export class Material extends EventDispatcher<{ dispose: {} }> {
  constructor();
  readonly isMaterial: true;
  readonly id: number;
  uuid: string;
  readonly type: string;
  readonly version: number;
  /** Not needed: materials track changes themselves. */
  set needsUpdate(value: boolean);
  setValues(values?: MaterialParameters): void;
  clone(): this;
  copy(source: Material): this;
  dispose(): void;
}
export interface Material extends MaterialProperties {}

export interface MeshBasicMaterialProperties extends MaterialProperties {
  color: Color;
  map: Texture | null;
  /** @deprecated Has no effect in rustgen. */
  aoMap: Texture | null;
  /** @deprecated Has no effect in rustgen. */
  aoMapIntensity: number;
  /** @deprecated Has no effect in rustgen. */
  specularMap: Texture | null;
  /** @deprecated Has no effect in rustgen. */
  reflectivity: number;
}
export type MeshBasicMaterialParameters = Values<MeshBasicMaterialProperties>;
export class MeshBasicMaterial extends Material {
  constructor(parameters?: MeshBasicMaterialParameters);
  readonly isMeshBasicMaterial: true;
  setValues(values?: MeshBasicMaterialParameters): void;
}
export interface MeshBasicMaterial extends MeshBasicMaterialProperties {}

export interface MeshStandardMaterialProperties extends MaterialProperties {
  color: Color;
  roughness: number;
  metalness: number;
  emissive: Color;
  emissiveIntensity: number;
  flatShading: boolean;
  map: Texture | null;
  /** Must have the same size and uv transform as `metalnessMap`. */
  roughnessMap: Texture | null;
  metalnessMap: Texture | null;
  normalMap: Texture | null;
  normalScale: Vector2;
  aoMap: Texture | null;
  aoMapIntensity: number;
  emissiveMap: Texture | null;
  /** @deprecated Has no effect in rustgen. */
  bumpMap: Texture | null;
  /** @deprecated Has no effect in rustgen. */
  bumpScale: number;
  /** @deprecated Has no effect in rustgen. */
  displacementMap: Texture | null;
  /** @deprecated Has no effect in rustgen. */
  displacementScale: number;
  /** @deprecated Has no effect in rustgen. */
  displacementBias: number;
  /** @deprecated Only tangent space is supported. */
  normalMapType: NormalMapTypes;
}
export type MeshStandardMaterialParameters = Values<MeshStandardMaterialProperties>;
export class MeshStandardMaterial extends Material {
  constructor(parameters?: MeshStandardMaterialParameters);
  readonly isMeshStandardMaterial: true;
  setValues(values?: MeshStandardMaterialParameters): void;
}
export interface MeshStandardMaterial extends MeshStandardMaterialProperties {}
