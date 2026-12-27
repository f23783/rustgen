import { NativeRenderer } from './native.js';
import { Bridge } from './bridge.js';
import { unsupported, warn } from './warn.js';
import { NoToneMapping, PCFShadowMap, SRGBColorSpace } from '../three/constants.js';
import { Vector2 } from '../three/math/Vector2.js';

/** three.js `WebGPURenderer` karşılığı. Çizmeden önce `await renderer.init()` gerekir; `setAnimationLoop` bunu kendi yapar. */
export class WebGPURenderer {
  constructor({ canvas, antialias } = {}) {
    if (antialias) warn('antialias is not available yet; setPixelRatio can draw at a higher resolution');
    this.domElement = canvas ?? document.createElement('canvas'); this.toneMapping = NoToneMapping; this.toneMappingExposure = 1; this.shadowMap = { enabled: false, type: PCFShadowMap };
    this._native = null; this._starting = null; this._turn = 0; this._ratio = 1; this._width = this.domElement.width; this._height = this.domElement.height; this._loop = null; this._frame = 0; this._camera = new Float32Array(20);
    const self = this; this.info = { render: { frame: 0, get calls() { return self._native?.draws ?? 0; }, get shadowCalls() { return self._native?.shadow_draws ?? 0; }, get uploadedBytes() { return self._native?.uploaded ?? 0; } } };
  }
  init() {
    if (this._starting !== null) return this._starting; const turn = this._turn;
    return this._starting = NativeRenderer.create(this.domElement).then(n => { if (turn !== this._turn) { n.free(); throw Error('rustgen: the renderer was disposed while starting'); } this._native = n; this._resize(); return this; })
      .catch(e => { if (turn === this._turn) this._starting = null; throw e; });
  }
  get initialized() { return this._native !== null; }
  setSize(width, height, style = true) {
    this._width = width; this._height = height; if (style && this.domElement.style) { this.domElement.style.width = width + 'px'; this.domElement.style.height = height + 'px'; } this._resize();
  }
  setPixelRatio(ratio) { this._ratio = ratio; this._resize(); }
  getPixelRatio() { return this._ratio; }
  getSize(target = new Vector2()) { return target.set(this._width, this._height); }
  getDrawingBufferSize(target = new Vector2()) { return target.set(this._width * this._ratio, this._height * this._ratio).floor().clampScalar(1, Infinity); }
  _resize() {
    const c = this.domElement, { x: w, y: h } = this.getDrawingBufferSize();
    if (c.width !== w) c.width = w; if (c.height !== h) c.height = h; this._native?.resize(w, h);
  }
  render(scene, camera) {
    if (this._native === null) throw Error('rustgen: call `await renderer.init()` first');
    if (!camera.isPerspectiveCamera) throw TypeError('rustgen: only PerspectiveCamera is supported');
    if (scene.parent !== null) throw Error('rustgen: only a top-level object can be drawn');
    const bridge = scene._bridge?.scene === scene ? scene._bridge : new Bridge(scene), c = this._camera; bridge.sync(this.shadowMap.enabled, camera._layers === null ? 1 : camera._layers.mask);
    c[0] = camera.getEffectiveFOV(); c[1] = camera.aspect; c[2] = camera.near; c[3] = camera.far; c.set(camera.matrixWorld.elements, 4);
    this._native.render(bridge.native, c, this.toneMapping, this.toneMappingExposure); this.info.render.frame++;
  }
  renderAsync(scene, camera) { return this.init().then(() => this.render(scene, camera)); }
  /** `callback(zaman)` her karede çağrılır; null durdurur. */
  async setAnimationLoop(callback) {
    cancelAnimationFrame(this._frame); const turn = this._loop = { callback }; if (callback === null) return; await this.init(); if (this._loop !== turn) return;
    const step = time => { this._frame = requestAnimationFrame(step); callback(time); }; this._frame = requestAnimationFrame(step);
  }
  /** Görünen örnek sayısını GPU'dan okur; yavaştır, hata ayıklamak için. */
  readVisibleCount() { return this._native.visible(); }
  dispose() { this._turn++; this.setAnimationLoop(null); this._native?.free(); this._native = null; this._starting = null; }
}
WebGPURenderer.prototype.type = 'WebGPURenderer'; WebGPURenderer.prototype.isWebGPURenderer = true; unsupported(WebGPURenderer, { autoClear: true, outputColorSpace: SRGBColorSpace });
