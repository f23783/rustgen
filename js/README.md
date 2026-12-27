# rustgen — JavaScript API'si

three.js r188'in sınıf adları ve davranışı; çizim Rust'ta (wasm + WebGPU). Var olan kodda değişen satır:

```js
import * as THREE from 'rustgen';           // önce: from 'three/webgpu'
const renderer = new THREE.WebGPURenderer();
await renderer.init();                       // three.js'te de böyle; setAnimationLoop bunu kendi yapar
```

Henüz npm'de değil. Deneme: `js/build.sh`, sonra `js/` klasörünü sun ve `ornek/` sayfasını aç. Import map'te `"three"` adını `index.js`'e çözersen değiştirilmemiş three.js eklentileri de çalışır; denenenler `OrbitControls`, `BufferGeometryUtils` ve `SkeletonUtils`.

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
- Yok: `InstancedMesh` ve `BatchedMesh` (gerekmez), `BackSide`, çoklu malzeme, çizgi, nokta, `Sprite`, `SkeletonHelper`, `SpotLight`, `HemisphereLight`, `OrthographicCamera`, `RenderTarget`, sis, kenar yumuşatma, düğüm malzemeleri (TSL), WebGL yedeği, TypeScript tipleri.

## Geliştirme
`node js/vendor.mjs` kopyalanan three.js dosyalarını yeniler. `(cd js && npm test)` wasm sahnesini gerçek three.js'le karşılaştırır (önce `js/build.sh` ve `(cd bench/web && npm ci)`). Piksel eşliği: `bench/eslik.sh`.
