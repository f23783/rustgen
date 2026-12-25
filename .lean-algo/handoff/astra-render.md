# Handoff — Astra / rustgen-render
Bu dosya tek kaynaktır. Baştan sona oku. Burada yazmayan bir algoritma seçme; sapma gerekiyorsa uygulama, raporda yaz.

## Görev
`crates/rustgen-render` içinde wgpu 31 ile GPU'nun yönettiği çizici. `rustgen-core`'un genel arayüzünü kullan (`crates/rustgen-core/src/*.rs`; gövdelerini şu an başka bir şerit dolduruyor, imzalar sabit).
- OWNS: `crates/rustgen-render/**`
- DOKUNMA: `crates/rustgen-core/**`, `crates/rustgen-web/**`, kök `Cargo.toml`, `bench/**`, `docs/**`, `.lean-algo/**`. git komutu çalıştırma. Yeni bağımlılık yok. Ağ yok.
- Komutlar: `CARGO_TARGET_DIR=target/lane-render nice -n 15 cargo check -p rustgen-render --all-targets --offline -j 6`; ayrıca `--target wasm32-unknown-unknown` ile `cargo check -p rustgen-render --lib` geçmeli.
- wgpu 31 API'sini hatırdan yazma: `~/.cargo/registry/src/*/wgpu-31.0.1` ve `wgpu-types-31*` kaynağına bak.

## Genel arayüz (sabit)
```rust
pub struct FrameStats { pub draw_calls: u32, pub uploaded_bytes: u64, pub nodes: u32 }
pub struct Renderer { /* özel */ }
impl Renderer {
    /// `format`: hedef biçimi. sRGB biçim değilse shader kendisi sRGB'ye kodlar.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self;
    /// Çağıran önce `scene.update()` çalıştırır. Bir kare kodlar ve gönderir.
    pub fn render(&mut self, scene: &Scene, camera: &PerspectiveCamera, target: &wgpu::TextureView, size: (u32, u32)) -> FrameStats;
    /// Sınama için: son karede grup başına GPU'nun yazdığı örnek sayılarının toplamı.
    pub async fn read_visible_count(&self) -> u32;
}
/// Yalnız varsayılan WebGPU sınırlarını iste; isteğe bağlı özellik isteme.
pub fn required_limits(adapter: &wgpu::Adapter) -> wgpu::Limits; // depolama tamponu boyutu sınırlarını bağdaştırıcının verdiği kadar yükselt
```

## Tasarım (sabit)
- Bütün geometriler tek köşe + tek indeks tamponunda; `base_vertex`, `first_index` ile seçilir.
- Depolama tamponları: `worlds: array<World>` (48 bayt, core düzeni), `meshes: array<MeshRef>` (16 bayt), `materials`, `geometries` (yerel küre), `node_batch: array<u32>` (slot → grup ya da NONE), `batch_base: array<u32>`, `indirect` (grup başına 5×u32, `instance_count` atomik), `visible: array<u32>`.
- Grup anahtarı = (Shading, Side, GeometryId). **Malzeme gruba girmez**; değerleri `materials[meshes[slot].material]` ile okunur.
- **A1 grup yerleşimi (yalnız `structure_version` ya da malzemenin shading/side'ı değişince):** tek geçişte grup başına görünür mesh say, sonra önek toplamıyla `base` hesapla. Sayılan işlem: grup başına 1 toplama; Lean `Layout.bases_cost` = k, `Layout.disjoint` ve `in_bounds` = GPU yazmaları çakışmaz ve taşmaz. Karşılaştırmalı sıralama yok. Grup tablosu yoğun dizidir (anahtar küçük tamsayıya çevrilir), HashMap yok.
- **Compute (workgroup 64):** slot başına: grup NONE ise çık; küre merkezini dünya matrisiyle taşı, yarıçapı en büyük eksen ölçeğiyle çarp, 6 düzlemle sına; görünüyorsa `j = atomicAdd(indirect[g].instance_count, 1)`, `visible[batch_base[g] + j] = slot`. `instance_count`'lar her kare başında sıfırlanır (kaynak kopyasından `copy_buffer_to_buffer`). 65535 workgroup sınırını aşan n için 2B dağıtım kullan.
- **Çizim:** `visible` tamponu örnek adımlı köşe tamponu olarak (u32, slot) `set_vertex_buffer(1, visible.slice(base*4..))` ile bağlanır; `first_instance` hep 0'dır, böylece `indirect-first-instance` gerekmez. Grup başına bir `draw_indexed_indirect`. Örneği 0 olan grup sorun değildir.
- **Yükleme:** `structure_version` değişmediyse yalnız `scene.dirty_ranges()` yüklenir (`queue.write_buffer`). Hiçbir şey değişmediyse düğüm verisi yüklenmez. `material_version` değişince yalnız malzemeler. Tamponlar gerektiğinde ×1,5 büyür, bağlama grupları o zaman yenilenir.
- Kare başına düğüm sayısıyla büyüyen CPU döngüsü ve kare başına ayırma YASAK (kirli aralık listesi dışında). Kare başına boru hattı/bağlama grubu oluşturma yasak.
- Derinlik Depth32Float, `less`, temizleme 1. Hedef boyutu değişince yenilenir. Ön yüz CCW; `Side::Double` culling yok ve arka yüzde normal ters çevrilir.
- Boş sahne, sıfır mesh, sıfır ışık çalışmalı (sıfır boyutlu tampon yok).
- Arka plan: `scene.background` (doğrusal) aynı çıkış kodlamasıyla.

## Gölgelendirme: three.js r188 ile aynı piksel
Hedef: aynı sahnede three.js WebGPURenderer ile kanal başına fark ≤ 2/255. Kaynağı oku, hatırdan yazma: `bench/web/node_modules/three/src/nodes/functions/PhysicalLightingModel.js`, `nodes/functions/BSDF/*`, `nodes/functions/material/getRoughness.js` ve `getGeometryRoughness.js`, `nodes/lighting/*`, `nodes/materials/MeshStandardNodeMaterial.js`. Çoklu saçılım/DFG düzeltmesi varsa onu da uygula. Ton eşleme yok. Basic: ışıksız renk. Emissive eklenir. Işıklar: Ambient, Directional (`direction` ışığa doğru), Point (three.js uzaklık azalması).
Normaller: ölçek düzgün olmasa da doğru (ters devrik; 3x3'ün kofaktörü yeter, işareti determinantla düzelt).
Işıklar küçük bir tamponda, dizi uzunluğu sınırı yok.

## Sınama
- `tests/wgsl.rs`: shader modülleri wgpu'nun yeniden dışa verdiği naga ile çözümlenip doğrulanır (GPU istemez); yeniden dışa verilmiyorsa bu testi atla ve raporda yaz.
- `tests/gpu.rs`: gerçek bağdaştırıcı ister. Yoksa **sessizce geçme**: `panic!("GPU yok")`. Kum havuzunda GPU görünmeyebilir; o zaman bu testleri yaz, derlendiğini göster, çalışmadığını açıkça raporla. İçerik: (a) `read_visible_count` = CPU'da `Frustum::intersects_sphere` ile sayılan, 20000 rastgele mesh, 5 kamera; (b) farklı malzemeli 1000 aynı geometri → 1 çizim; (c) değişiklik yoksa ikinci karede düğüm verisi yüklenmez, tek düğüm oynayınca en fazla birkaç yüz bayt; (d) mesh silince/ekleyince/gizleyince sayı doğru; (e) ölçeklenmiş ve döndürülmüş küpün doğru yerde çizildiğini piksel okuyarak doğrula; (f) boş sahne arka plan rengini verir.
- `examples/shot.rs`: `cargo run --release -p rustgen-render --example shot -- <n> <t> <çıktı.png>`; `bench/web/scene.js` ve `bench/web/three.html`'deki sahnenin birebir aynısı (aynı LCG, konum, Euler XYZ açıları, geometriler, 8 malzeme, ışıklar, arka plan, `cameraAt(t)`), 1280×720.

## Kabul
İki `cargo check` de temiz, clippy uyarısız, `todo!()` yok, sahte uygulama yok.
## Teslim
Kısa rapor: ne yaptın, neyi gerçekten çalıştırdın (çıktıyla), neyi çalıştıramadın, sapmalar.
