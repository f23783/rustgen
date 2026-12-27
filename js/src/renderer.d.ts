import { Object3D } from './node.js';
import { PerspectiveCamera } from './objects.js';
import { ColorSpace, ShadowMapType, ToneMapping } from '../three/constants.js';
import { Vector2 } from '../three/math/Vector2.js';

export interface WebGPURendererParameters {
  canvas?: HTMLCanvasElement;
  /** Henüz yok; `true` konsola uyarı düşürür. */
  antialias?: boolean;
  /** Yok sayılır: her zaman yüksek başarımlı GPU istenir. */
  powerPreference?: 'low-power' | 'high-performance';
}

/** WebGPU gerekir. `render`'dan önce `await renderer.init()` çağır; `setAnimationLoop` ve `renderAsync` bunu kendi yapar. */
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
      /** Son karenin çizim komutu sayısı. */
      readonly calls: number;
      readonly shadowCalls: number;
      /** Son karede GPU'ya giden bayt. */
      readonly uploadedBytes: number;
    };
  };
  readonly initialized: boolean;
  /** @deprecated rustgen'de etkisi yok. */
  autoClear: boolean;
  /** @deprecated Çıktı her zaman sRGB'dir. */
  outputColorSpace: ColorSpace;
  init(): Promise<this>;
  setSize(width: number, height: number, updateStyle?: boolean): void;
  setPixelRatio(ratio: number): void;
  getPixelRatio(): number;
  getSize(target?: Vector2): Vector2;
  getDrawingBufferSize(target?: Vector2): Vector2;
  /** `scene`: ebeveyni olmayan herhangi bir nesne. */
  render(scene: Object3D, camera: PerspectiveCamera): void;
  renderAsync(scene: Object3D, camera: PerspectiveCamera): Promise<void>;
  /** `null` durdurur. */
  setAnimationLoop(callback: ((time: DOMHighResTimeStamp) => void) | null): Promise<void>;
  /** Görünen mesh sayısını GPU'dan okur; yavaştır, hata ayıklamak için. */
  readVisibleCount(): Promise<number>;
  dispose(): void;
}
