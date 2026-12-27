// These loaders are rustgen's own; use them instead of the ones in three/addons.
import { Object3D } from './node.js';
import { Group, PerspectiveCamera } from './objects.js';
import { AnimationClip } from '../three/animation/AnimationClip.js';
import { DataTextureLoader, DataTextureLoaderTexData } from '../three/loaders/DataTextureLoader.js';
import { Loader, OnErrorCallback, OnProgressCallback } from '../three/loaders/Loader.js';
import { Texture } from '../three/textures/Texture.js';

export class TextureLoader extends Loader<Texture> {
  load(url: string, onLoad?: (texture: Texture) => void, onProgress?: OnProgressCallback, onError?: OnErrorCallback): Texture;
}

/** Radiance `.hdr`. */
export class HDRLoader extends DataTextureLoader {
  parse(buffer: ArrayBuffer): DataTextureLoaderTexData;
}

export interface GLTF {
  scene: Group;
  scenes: Group[];
  cameras: PerspectiveCamera[];
  animations: AnimationClip[];
  asset: { version?: string; minVersion?: string; generator?: string; copyright?: string; extensions?: any; extras?: any };
  parser: {
    /** The file's JSON. */
    json: any;
    /** Object → glTF node. */
    associations: Map<Object3D, { nodes: number }>;
  };
  userData: Record<string, any>;
  /** One line for every ignored feature. */
  warnings: string[];
}

/** Draco, meshopt and KTX2 are not supported. */
export class GLTFLoader extends Loader<GLTF> {
  load(url: string, onLoad: (gltf: GLTF) => void, onProgress?: OnProgressCallback, onError?: OnErrorCallback): void;
  /** `path`: the folder external buffers and images are fetched from. */
  parse(data: ArrayBuffer | string, path: string, onLoad: (gltf: GLTF) => void, onError?: OnErrorCallback): void;
  parseAsync(data: ArrayBuffer | string, path?: string): Promise<GLTF>;
}
