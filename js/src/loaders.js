import { decode_hdr, decode_image, GltfAsset } from './native.js';
import { DirectionalLight, Group, Mesh, PerspectiveCamera, PointLight } from './objects.js';
import { snapshot } from './bridge.js';
import { Bone, Skeleton, SkinnedMesh } from './skinning.js';
import { gltfTracks } from './animation.js';
import { AnimationClip } from '../three/animation/AnimationClip.js';
import { PropertyBinding } from '../three/animation/PropertyBinding.js';
import { Matrix4 } from '../three/math/Matrix4.js';
import { MeshBasicMaterial, MeshStandardMaterial } from './materials.js';
import * as C from '../three/constants.js';
import { BufferAttribute } from '../three/core/BufferAttribute.js';
import { BufferGeometry } from '../three/core/BufferGeometry.js';
import { DataTextureLoader } from '../three/loaders/DataTextureLoader.js';
import { FileLoader } from '../three/loaders/FileLoader.js';
import { Loader } from '../three/loaders/Loader.js';
import { Texture } from '../three/textures/Texture.js';

const NONE = 0xffffffff;
/** Alt sınıf `_read(baytlar, url)` verir; indirme three.js'in FileLoader'ıyla yapılır. */
class BinaryLoader extends Loader {
  load(url, onLoad, onProgress, onError) {
    const file = new FileLoader(this.manager).setPath(this.path).setResponseType('arraybuffer').setRequestHeader(this.requestHeader).setWithCredentials(this.withCredentials);
    const full = this.manager.resolveURL(this.path + url); this.manager.itemStart(full);
    file.loadAsync(url, onProgress).then(b => this._read(b, full)).then(v => onLoad?.(v)).catch(e => { this.manager.itemError(full); if (onError) onError(e); else console.error(e); }).finally(() => this.manager.itemEnd(full));
  }
}

const browserImage = async bytes => createImageBitmap(new Blob([bytes]), { premultiplyAlpha: 'none', colorSpaceConversion: 'none' });
/** PNG ve JPEG wasm'da kayıpsız çözülür; ötekiler (WebP, AVIF) tarayıcıya kalır. */
async function image(bytes) { const b = new Uint8Array(bytes); return b[0] === 0x89 || (b[0] === 0xff && b[1] === 0xd8) ? decode_image(b) : browserImage(bytes); }
class ImageBytesLoader extends BinaryLoader { _read(bytes) { return image(bytes); } }
export class TextureLoader extends Loader {
  load(url, onLoad, onProgress, onError) {
    const texture = new Texture(), loader = new ImageBytesLoader(this.manager).setPath(this.path).setRequestHeader(this.requestHeader).setWithCredentials(this.withCredentials);
    loader.load(url, i => { texture.image = i; texture.needsUpdate = true; onLoad?.(texture); }, onProgress, onError); return texture;
  }
}

export class HDRLoader extends DataTextureLoader {
  parse(buffer) { const h = decode_hdr(new Uint8Array(buffer)), out = { width: h.width, height: h.height, data: h.data(), type: C.HalfFloatType, colorSpace: C.LinearSRGBColorSpace, flipY: true, generateMipmaps: false }; h.free(); return out; }
}

/** glTF geometrisi. Köşeler wasm'da durur; `attributes` ancak okunursa JS'e kopyalanır ve o andan sonra düzenlenebilir. */
class LoadedGeometry extends BufferGeometry {
  constructor(data) { super(); this._data = data; this.morphTargetsRelative = data !== undefined && data.morph_count() > 0; }
  _open() {
    const d = this._data; if (d === undefined || this._opened) return; this._opened = true; const a = this._attributes, put = (k, v, n) => { a[k] = new BufferAttribute(v, n); };
    put('position', d.position(), 3); put('normal', d.normal(), 3); put('uv', d.uv(), 2); if (d.extended()) { put('uv1', d.uv1(), 2); put('color', d.color(), 4); put('tangent', d.tangent(), 4); } if (d.skinned()) { put('skinIndex', d.joints(), 4); put('skinWeight', d.weights(), 4); } this._index = new BufferAttribute(d.index(), 1);
    const read = k => Array.from({ length: d.morph_count() }, (_, i) => d.morph_target(i, k)), morph = (name, list) => { if (list.some(v => v.length > 0)) this._morph[name] = list.map(v => new BufferAttribute(v, 3)); }; morph('position', read(0)); morph('normal', read(1)); this._base = snapshot(this);
  }
  get attributes() { this._open(); return this._attributes; }
  set attributes(v) { this._open(); this._attributes = v; }
  get index() { this._open(); return this._index; }
  set index(v) { this._open(); this._index = v; }
  get morphAttributes() { this._open(); return this._morph; }
  set morphAttributes(v) { this._open(); this._morph = v; }
}

const magnify = l => l ? C.LinearFilter : C.NearestFilter, wraps = [C.RepeatWrapping, C.ClampToEdgeWrapping, C.MirroredRepeatWrapping];
function minify(f) { if (!(f & 64)) return magnify(f & 32); return f & 32 ? f & 128 ? C.LinearMipmapLinearFilter : C.LinearMipmapNearestFilter : f & 128 ? C.NearestMipmapLinearFilter : C.NearestMipmapNearestFilter; }

/** three.js `LoaderUtils.resolveURL`. */
function resolve(url, path) { if (/^https?:\/\//i.test(path) && url.startsWith('/') && !url.startsWith('//')) path = path.replace(/(^https?:\/\/[^/]+).*/i, '$1'); return /^(https?:)?\/\/|^blob:/i.test(url) ? url : path + url; }
/** Rust tarafı kaynağı çözülmüş adıyla arar. */
function plain(uri) { try { return decodeURIComponent(uri); } catch { return uri; } }

export class GLTFLoader extends BinaryLoader {
  _read(bytes, url) { return this.parseAsync(bytes, this.resourcePath || url.slice(0, url.lastIndexOf('/') + 1)); }
  parse(data, path, onLoad, onError) { this.parseAsync(data, path).then(onLoad, onError); }
  /** `data`: GLB ya da glTF JSON (ArrayBuffer ya da metin). Dış tampon ve görüntüler `path`'e göre indirilir. */
  async parseAsync(data, path = '') {
    const bytes = typeof data === 'string' ? new TextEncoder().encode(data) : new Uint8Array(data), names = [], files = [];
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), glb = bytes.length >= 20 && view.getUint32(0, true) === 0x46546c67;
    const json = JSON.parse(new TextDecoder().decode(glb ? bytes.subarray(20, 20 + view.getUint32(12, true)) : bytes));
    for (const { uri } of [...json.buffers ?? [], ...json.images ?? []]) if (uri && !/^data:/i.test(uri) && !names.includes(uri)) names.push(uri);
    const loader = new FileLoader(this.manager).setResponseType('arraybuffer').setRequestHeader(this.requestHeader).setWithCredentials(this.withCredentials);
    files.push(...(await Promise.all(names.map(n => loader.loadAsync(resolve(n, path))))).map(b => new Uint8Array(b)));
    const asset = GltfAsset.parse(bytes, names.map(plain), files); try { return this._build(asset, json); } finally { asset.free(); }
  }
  _build(asset, json) {
    const range = n => Array.from({ length: n }, (_, i) => i), sources = range(asset.texture_count()).map(i => { const f = asset.format(i); return { f, texture: null, image: asset.image(i) }; });
    const texture = (words, at) => {
      if (words[at] === NONE) return null; const s = sources[words[at]], m = new Float32Array(words.buffer, words.byteOffset + (at + 2) * 4, 6), plain = m[0] === 1 && m[1] === 0 && m[2] === 0 && m[3] === 0 && m[4] === 1 && m[5] === 0 && words[at + 1] === 0;
      if (plain && s.texture) return s.texture;
      const t = new Texture(s.image); if (s.source) t.source = s.source; else s.source = t.source; t.version = 1; const f = s.f; t.wrapS = wraps[f & 3]; t.wrapT = wraps[f >> 2 & 3]; t.magFilter = magnify(f & 16); t.minFilter = minify(f); t.generateMipmaps = (f & 64) !== 0;
      t.colorSpace = f & 256 ? C.SRGBColorSpace : C.NoColorSpace; t.flipY = false; t.channel = words[at + 1];
      if (plain) s.texture = t; else { t.matrixAutoUpdate = false; t.matrix.set(m[0], m[1], m[2], m[3], m[4], m[5], 0, 0, 1); } return t;
    };
    const materials = range(asset.material_count()).map(i => {
      const w = asset.material(i), f = new Float32Array(w.buffer, w.byteOffset, w.length), bits = w[1], basic = (bits & 1) !== 0, m = basic ? new MeshBasicMaterial() : new MeshStandardMaterial(); m.name = asset.material_name(i) ?? '';
      m.side = bits & 2 ? C.DoubleSide : C.FrontSide; m.alphaTest = bits & 4 ? f[2] : 0; m.transparent = (bits & 8) !== 0; m.depthWrite = !m.transparent; m.vertexColors = (bits & 16) !== 0; m.color.setRGB(f[3], f[4], f[5]); m.opacity = f[11]; m.map = texture(w, 16);
      if (!basic) { m.flatShading = (bits & 32) !== 0; m.emissive.setRGB(f[6], f[7], f[8]); m.roughness = f[9]; m.metalness = f[10]; m.normalScale.set(f[12], f[13]); m.aoMapIntensity = f[14]; m.roughnessMap = m.metalnessMap = texture(w, 24); m.normalMap = texture(w, 32); m.aoMap = texture(w, 40); m.emissiveMap = texture(w, 48); }
      return m;
    });
    const geometries = range(asset.geometry_count()).map(i => new LoadedGeometry(asset.geometry(i))), w = asset.nodes(), f = new Float32Array(w.buffer, w.byteOffset, w.length), all = [], byNode = new Map(), names = new Map();
    // three.js `createUniqueName`: animasyon izleri düğümü bu adla bulur.
    const unique = name => { const s = PropertyBinding.sanitizeNodeName(name ?? ''), n = names.get(s); names.set(s, n === undefined ? 0 : n + 1); return n === undefined ? s : `${s}_${n + 1}`; };
    const title = json.scenes?.[json.scene ?? 0]?.name, sceneName = title ? unique(title) : '';
    const joints = range(asset.skin_count()).map(i => asset.joints(i)), bones = new Set(joints.flatMap(j => [...j])), skinned = [], drawn = [];
    for (let k = 0; k < w.length; k += 15) {
      const source = w[k + 3], def = source === NONE ? {} : json.nodes[source], mesh = w[k + 1] === NONE ? null : new (w[k + 4] === NONE ? Mesh : SkinnedMesh)(geometries[w[k + 1]], materials[w[k + 2]]), bone = source !== NONE && bones.has(source), node = bone ? new Bone() : mesh ?? new Group();
      if (mesh !== null) { drawn.push([mesh, source === NONE ? w[w[k] * 15 + 3] : source]); if (bone) node.add(mesh); }   // kemik kimliğini korur, mesh onun altına girer
      node.quaternion.set(f[k + 5], f[k + 6], f[k + 7], f[k + 8]); node.position.set(f[k + 9], f[k + 10], f[k + 11]); node.scale.set(f[k + 12], f[k + 13], f[k + 14]); if (w[k + 4] !== NONE) skinned.push([mesh, w[k + 4]]);
      if (source !== NONE) { if (def.extras) node.userData = { ...def.extras }; if (def.name) { node.userData.name = def.name; node.name = unique(def.name); } byNode.set(source, node); } if (k > 0) all[w[k]].add(node); all.push(node);
    }
    const morphs = new Map();   // glTF düğümü → ağırlık izinin yazacağı mesh'ler
    for (const [mesh, at] of drawn) {
      const { mesh: m, weights } = json.nodes[at], def = json.meshes[m], names = def.extras?.targetNames, values = mesh.morphTargetInfluences; if (!mesh.name) mesh.name = unique(def.name || 'mesh_' + m); if (values === undefined) continue;
      (weights ?? def.weights ?? []).slice(0, values.length).forEach((w, i) => { values[i] = w; }); if (Array.isArray(names) && names.length === values.length) mesh.morphTargetDictionary = Object.fromEntries(names.map((n, i) => [n, i])); if (morphs.has(at)) morphs.get(at).push(mesh); else morphs.set(at, [mesh]);
    }
    const skeletons = joints.map((j, i) => { const m = asset.inverse_bind(i); return new Skeleton([...j].map(n => byNode.get(n)), [...j].map((_, k) => new Matrix4().fromArray(m, k * 16))); }), bind = new Matrix4(); for (const [node, skin] of skinned) node.bind(skeletons[skin], bind);
    const animations = range(asset.animation_count()).map(i => new AnimationClip(asset.animation_name(i) || 'animation_' + i, undefined, gltfTracks(asset, i, byNode, morphs)));
    const l = asset.lights(); for (let k = 0; k < l.length; k += 7) {
      const light = l[k + 1] === 1 ? new DirectionalLight(0xffffff, l[k + 5]) : new PointLight(0xffffff, l[k + 5], l[k + 6]); light.color.setRGB(l[k + 2], l[k + 3], l[k + 4]); light.position.set(0, 0, 0); if (light.isDirectionalLight) { light.target.position.set(0, 0, -1); light.add(light.target); } byNode.get(l[k]).add(light);
    }
    const c = asset.cameras(), cameras = []; for (let k = 0; k < c.length; k += 5) { const camera = new PerspectiveCamera(c[k + 1], c[k + 2], c[k + 3], c[k + 4]); byNode.get(c[k]).add(camera); cameras.push(camera); }
    const scene = all[0]; scene.name = sceneName; const warnings = asset.warnings(); for (const m of warnings) console.warn('rustgen glTF: ' + m);
    const associations = new Map([...byNode].map(([nodes, o]) => [o, { nodes }]));   // three.js'teki gibi: nesne → glTF düğümü
    return { scene, scenes: [scene], cameras, parser: { json, associations }, animations, asset: json.asset ?? {}, userData: {}, warnings };
  }
}
