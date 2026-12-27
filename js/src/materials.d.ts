// Malzemeler. @deprecated işaretli özellikler okunur ve yazılır ama çizime etkisi yoktur; varsayılandan farklı değer konsola bir kez uyarı düşürür.
import { Blending, NormalMapTypes, Side } from '../three/constants.js';
import { EventDispatcher } from '../three/core/EventDispatcher.js';
import { Color, ColorRepresentation } from '../three/math/Color.js';
import { Vector2 } from '../three/math/Vector2.js';
import { Texture } from '../three/textures/Texture.js';

type Values<T> = { [K in keyof T]?: T[K] extends Color ? ColorRepresentation : T[K] };

export interface MaterialProperties {
  name: string;
  userData: Record<string, any>;
  /** `BackSide` iki yüzlü çizilir. */
  side: Side;
  opacity: number;
  transparent: boolean;
  alphaTest: number;
  vertexColors: boolean;
  /** Yalnız saydam malzemede etkili; saydam yüzey derinliğe hiç yazmaz. */
  depthWrite: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  blending: Blending;
  /** @deprecated rustgen'de etkisi yok; `mesh.visible` kullan. */
  visible: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  depthTest: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  colorWrite: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  alphaHash: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  alphaToCoverage: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  premultipliedAlpha: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  polygonOffset: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  polygonOffsetFactor: number;
  /** @deprecated rustgen'de etkisi yok. */
  polygonOffsetUnits: number;
  /** @deprecated rustgen'de etkisi yok. */
  dithering: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  toneMapped: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  clippingPlanes: unknown[] | null;
  /** @deprecated rustgen'de etkisi yok. */
  clipShadows: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  shadowSide: Side | null;
  /** @deprecated rustgen'de etkisi yok. */
  stencilWrite: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  precision: 'highp' | 'mediump' | 'lowp' | null;
  /** @deprecated rustgen'de etkisi yok. */
  forceSinglePass: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  wireframe: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  fog: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  alphaMap: Texture | null;
  /** @deprecated rustgen'de etkisi yok; `scene.environment` kullan. */
  envMap: Texture | null;
  /** @deprecated rustgen'de etkisi yok; `scene.environmentIntensity` kullan. */
  envMapIntensity: number;
  /** @deprecated rustgen'de etkisi yok. */
  lightMap: Texture | null;
  /** @deprecated rustgen'de etkisi yok. */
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
  /** Gerekmez: malzeme değişikliği kendisi izler. */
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
  /** @deprecated rustgen'de etkisi yok. */
  aoMap: Texture | null;
  /** @deprecated rustgen'de etkisi yok. */
  aoMapIntensity: number;
  /** @deprecated rustgen'de etkisi yok. */
  specularMap: Texture | null;
  /** @deprecated rustgen'de etkisi yok. */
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
  /** `metalnessMap` ile aynı boyutta ve aynı uv dönüşümünde olmalı. */
  roughnessMap: Texture | null;
  metalnessMap: Texture | null;
  normalMap: Texture | null;
  normalScale: Vector2;
  aoMap: Texture | null;
  aoMapIntensity: number;
  emissiveMap: Texture | null;
  /** @deprecated rustgen'de etkisi yok. */
  bumpMap: Texture | null;
  /** @deprecated rustgen'de etkisi yok. */
  bumpScale: number;
  /** @deprecated rustgen'de etkisi yok. */
  displacementMap: Texture | null;
  /** @deprecated rustgen'de etkisi yok. */
  displacementScale: number;
  /** @deprecated rustgen'de etkisi yok. */
  displacementBias: number;
  /** @deprecated Yalnız teğet uzayı desteklenir. */
  normalMapType: NormalMapTypes;
}
export type MeshStandardMaterialParameters = Values<MeshStandardMaterialProperties>;
export class MeshStandardMaterial extends Material {
  constructor(parameters?: MeshStandardMaterialParameters);
  readonly isMeshStandardMaterial: true;
  setValues(values?: MeshStandardMaterialParameters): void;
}
export interface MeshStandardMaterial extends MeshStandardMaterialProperties {}
