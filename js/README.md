# rustgen

**In English:** three.js r188's class names and behaviour on a GPU-driven renderer written in Rust (WebAssembly + WebGPU). Change the import, keep your scene code. TypeScript types included. Needs a browser with WebGPU; there is no WebGL fallback. The rest of the documentation is in Turkish.

three.js r188'in sınıf adları ve davranışı; çizim Rust'ta (wasm + WebGPU). Ölçümler ve kaynak: [github.com/f23783/rustgen](https://github.com/f23783/rustgen).

```sh
npm install rustgen
```

Var olan kodda değişen satır:

```js
import * as THREE from 'rustgen';           // önce: from 'three/webgpu'
const renderer = new THREE.WebGPURenderer();
await renderer.init();                       // three.js'te de böyle; setAnimationLoop bunu kendi yapar
```

Paketleyici şart değil: paket düz ES modülleridir, `index.js`'i import map ile gösterip klasörü sunman yeter. wasm dosyası (650 KB gzip) içe aktarırken kendiliğinden iner.

## three.js eklentileri, TypeScript ve paketleyiciler
Değiştirilmemiş eklentiler, `three` adı rustgen'e çözülürse çalışır; denenenler `OrbitControls`, `BufferGeometryUtils` ve `SkeletonUtils`. Bunun için `three`'yi de kur ve yalnız tam `three` adını yönlendir:

```js
// vite.config.js
export default {
  resolve: { alias: [{ find: /^three$/, replacement: 'rustgen' }] },   // webpack: alias: { three$: 'rustgen' }
  optimizeDeps: { exclude: ['rustgen', 'three'] },                      // Vite 7 ve öncesinde gerekli
  build: { target: 'es2022' },                                          // Vite 6 ve öncesinde gerekli
};
```

Tipler paketin içindedir. three.js'ten kopyalanan sınıflarınki `@types/three`'nindir; desteklenmeyen sınıf derlenmez, etkisi olmayan özellik editörde üstü çizili görünür. Eklentilerin tipleri için `@types/three` kur ve `tsconfig.json`'a `"paths": { "three": ["./node_modules/rustgen"] }` ekle.

Denenenler: Vite 6, 7 ve 8, webpack 5, paketleyicisiz import map, TypeScript 5.9 ve 7.1. esbuild tek başına wasm dosyasını taşımaz: `pkg/rustgen_web_bg.wasm`'ı çıktının bir üstündeki `pkg/` klasörüne kopyala ya da `--external:rustgen` kullan. Node'da içe aktarmak ve sahne kurmak çalışır, çizmek tarayıcı ister.

## Var
- **Sahne:** `Object3D`, `Group`, `Mesh`, `Scene` (renk ya da HDR arka plan, ortam haritası), `PerspectiveCamera`, `AmbientLight`, `DirectionalLight`, `PointLight`, gölgeler, katmanlar.
- **Malzeme:** `MeshStandardMaterial`, `MeshBasicMaterial`; `map`, `normalMap`, `roughnessMap`, `metalnessMap`, `aoMap`, `emissiveMap`, `alphaTest`, `transparent`, köşe rengi.
- **Animasyon:** `AnimationMixer`, `AnimationAction`, `AnimationClip`, bütün iz türleri, `AnimationUtils`, `SkinnedMesh`, `Skeleton`, `Bone`. `SkeletonUtils.clone` değiştirilmeden çalışır.
- **Morph:** `morphAttributes` (konum, normal, renk; göreli ya da mutlak), `morphTargetInfluences`, `morphTargetDictionary`, `updateMorphTargets`, glTF hedefleri, varsayılan ağırlıkları, adları ve ağırlık izleri. Hedef sayısının sınırı yok; iskelet, gölge, maske ve saydamlıkla birlikte çalışır.
- **Yükleyici:** `GLTFLoader`, `TextureLoader`, `HDRLoader`; bunlar rustgen'in kendisinin, `three/addons`'tan alma.
- **three.js'ten değiştirilmeden kopyalanan (MIT, `three/`):** bütün matematik sınıfları, bütün hazır geometriler, `BufferGeometry`, eğriler, `Raycaster`, dokular, `FileLoader`, `Controls`.

## Hız için bilmen gerekenler
- Bir karenin JS bedeli **değişen** nesne sayısıyla büyür, toplamla değil. `matrixAutoUpdate = false`, elle birleştirme ya da `BatchedMesh` gerekmez.
- Aynı geometri ve malzemeyi paylaş; tek tek yazılmış mesh'ler kendiliğinden tek çizimde toplanır.
- Çok nesneyi tek çağrıda sil: `scene.remove(...liste)`. Tek tek silmek, three.js'te olduğu gibi, büyük `children` dizisini her seferinde kaydırır.
- Animasyonlu kemiğin değeri wasm'da durur; `bone.position` okumak onu çeker. Her karede bütün kemikleri okumak bu kazancı geri verir.
- `morphTargetInfluences` three.js'teki gibi düz bir dizidir: istediğin an yaz, ayrı çağrı gerekmez. Bedeli kare başına ağırlık sayısı kadar karşılaştırmadır. Ağırlığı sıfır olan ya da köşeyi oynatmayan hedefin GPU'da bedeli yoktur.
- Nesne eklemek, silmek, gizlemek bütün sahnenin GPU'ya yeniden yüklenmesine yol açar (50 bin nesnede 3,4 MB). Geometri içeriği değiştirmek bütün geometrileri yeniden yükler; her karede yapma.

## three.js'ten farklar
- Etkisi olmayan bir özelliğe varsayılandan farklı değer yazılırsa konsola bir kez uyarı düşer.
- `position`, `color` gibi alanlar değişikliği kendisi izler. `updateMatrixWorld()` ve `updateProjectionMatrix()` durur ama gerekmez; malzemede `needsUpdate` da gerekmez. Dokuda ve geometri niteliğinde `needsUpdate = true` gerekir.
- `matrixAutoUpdate = false` three.js'teki gibi çalışır (`matrix`'e yazdıktan sonra `updateMatrixWorld()` ya da `matrixWorldNeedsUpdate = true`), ama kayma (shear) saklanmaz.
- glTF morph hedefinde `POSITION` ya da `NORMAL` yoksa kayma sıfırdır (glTF kuralı); three.js oraya temel niteliği koyar ve onu ikinci kez ekler.
- Aynı glTF mesh'ini kullanan iki düğümün mesh'leri ayrı ad alır. three.js ikisine aynı adı verir ve ağırlık izini ilkine yazar.
- `morphTargetInfluences[ad]` gibi tek hedefli iz, aynı mesh'in bütün dizisini yazan izden sonra uygulanır; three.js'te sıra, eylemlerin başlama sırasıdır.
- Aynı anda çizilen iki ağaç ortak nesne içeremez; yalnız en üstteki nesne çizilir.
- Tuval her zaman opaktır; `scene.background = null` siyahtır.
- Saydam yüzeyler derinliğe yazmaz (`depthWrite: false` gibi).
- `SkinnedMesh.bindMode` yalnız `AttachedBindMode` (glTF kuralı). Kemikler sahnede olmalıdır.
- `dispose()` GPU kopyasını, onu kullanan son nesne gidince bırakır. Ortam haritaları sahneyle yaşar.
- Yok: `InstancedMesh` ve `BatchedMesh` (gerekmez), `BackSide`, çoklu malzeme, çizgi, nokta, `Sprite`, `SkeletonHelper`, `SpotLight`, `HemisphereLight`, `OrthographicCamera`, `RenderTarget`, sis, kenar yumuşatma, düğüm malzemeleri (TSL), WebGL yedeği.

## Geliştirme
`js/build.sh` wasm'ı derler. `node js/vendor.mjs` kopyalanan three.js dosyalarını ve tipleri yeniler. `(cd js && npm test)` wasm sahnesini gerçek three.js'le, tipleri de çalışan API'yle karşılaştırır (önce `(cd bench/web && npm ci)` ve `(cd js && npm ci)`). Örnek sayfa: `js/`'yi sun, `ornek/`'i aç. Piksel eşliği: `bench/eslik.sh`.
