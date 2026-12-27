import { Object3D } from './node.js';
import { PerspectiveCamera } from './objects.js';
import { ColorSpace, ShadowMapType, ToneMapping } from '../three/constants.js';
import { Vector2 } from '../three/math/Vector2.js';

export interface WebGPURendererParameters {
  canvas?: HTMLCanvasElement;
  /** Not there yet; `true` logs a warning to the console. */
  antialias?: boolean;
  /** Ignored: the high-performance GPU is always requested. */
  powerPreference?: 'low-power' | 'high-performance';
}

/** Needs WebGPU. Call `await renderer.init()` before `render`; `setAnimationLoop` and `renderAsync` do it by themselves. */
export class WebGPURenderer {
  constructor(parameters?: WebGPURendererParameters);
  readonly isWebGPURenderer: true;
  readonly type: string;
  readonly domElement: HTMLCanvasElement;
  toneMapping: ToneMapping;
  toneMappingExposure: number;
  readonly shadowMap: { enabled: boolean; type: ShadowMapType };
  readonly info: {
    readonly render: {
      readonly frame: number;
      /** Number of draw commands in the last frame. */
      readonly calls: number;
      readonly shadowCalls: number;
      /** Bytes sent to the GPU in the last frame. */
      readonly uploadedBytes: number;
    };
  };
  readonly initialized: boolean;
  /** @deprecated Has no effect in rustgen. */
  autoClear: boolean;
  /** @deprecated The output is always sRGB. */
  outputColorSpace: ColorSpace;
  init(): Promise<this>;
  setSize(width: number, height: number, updateStyle?: boolean): void;
  setPixelRatio(ratio: number): void;
  getPixelRatio(): number;
  getSize(target?: Vector2): Vector2;
  getDrawingBufferSize(target?: Vector2): Vector2;
  /** `scene`: any object without a parent. */
  render(scene: Object3D, camera: PerspectiveCamera): void;
  renderAsync(scene: Object3D, camera: PerspectiveCamera): Promise<void>;
  /** `null` stops it. */
  setAnimationLoop(callback: ((time: DOMHighResTimeStamp) => void) | null): Promise<void>;
  /** Reads the number of visible meshes back from the GPU; slow, for debugging. */
  readVisibleCount(): Promise<number>;
  dispose(): void;
}
