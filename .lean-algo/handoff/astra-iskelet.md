# Devir: iskelet (skinning), rustgen v0.8
Çekirdeğe iskelet verisi, çiziciye GPU'da iskelet deformasyonu ekle. Animasyon örneklemeyi, glTF'i, wasm köprüsünü ve JS'i aynı anda Atlas yazıyor.

## Sahip olduğun dosyalar
`crates/rustgen-core/src/{scene.rs,scene/tests.rs,geometry.rs}` + yeni `crates/rustgen-core/src/skin.rs`, `crates/rustgen-core/src/lib.rs` (yalnız kendi `mod`/`use` satırların), `crates/rustgen-render/**`.
**Dokunma:** `crates/rustgen-core/src/animation.rs`, `crates/rustgen-gltf`, `crates/rustgen-web`, `js/`, `bench/`, `docs/`, `README.md`, git. `Geometry` yapısını elle kuran dış kod varsa kırılmaması için alan eklerken `Geometry::new` aynı kalsın.

## Çekirdek sözleşmesi (imzalar kesin)
```rust
/// Köşeyi etkileyen dört kemik. `joints`: iskeletteki sıra; ağırlıkların toplamı 1 olmalı.
#[repr(C)] #[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct VertexSkin { pub joints: [u16; 4], pub weights: [f32; 4] }
// Geometry'ye yeni alan:  pub skin: Vec<VertexSkin>   // boş ya da `vertices` uzunluğunda

pub struct SkinId(pub u32);              // Copy, Eq, Hash, Ord ... diğer kimlikler gibi
pub struct Skin { pub joints: Vec<Option<NodeId>>, pub inverse_bind: Vec<Affine3A> }   // aynı uzunluk
// matris[j] = dünya(joints[j]) * inverse_bind[j]. Silinmiş ya da None düğümün dünyası birim matristir (three.js gibi).
impl Scene {
    pub fn add_skin(&mut self, s: Skin) -> SkinId;
    pub fn set_skin(&mut self, id: SkinId, s: Skin);          // numara kalır; boş iskelet geçerlidir
    pub fn skins(&self) -> &[Skin];
    /// Mesh'i iskelete bağlar; None çözer. Bağlı mesh'in kendi dünya matrisi köşe konumunu ETKİLEMEZ (three.js AttachedBindMode, glTF kuralı).
    pub fn set_mesh_skin(&mut self, id: NodeId, skin: Option<SkinId>) -> Result<(), SceneError>;
    pub fn mesh_skin(&self, id: NodeId) -> Option<SkinId>;
    pub fn skin_version(&self) -> u64;                        // add/set_skin'de artar
}
```
- Mesh–iskelet bağı silme, sıkıştırma, sıralama ve `set_mesh`'ten sağ çıkar. `MeshRef` 16 bayt kalır: bağ `flags`'in 2. bitinden yukarısına (`iskelet + 1`) yazılabilir ya da ayrı dizi; seçimini sen yap ama CAST/RECEIVE anlamı ve `set_shadow` bozulmasın. Bağ değişince `structure_version` artar.
- Mesh iskelete bağlı ama geometrisinde `skin` yoksa (ya da tersi) sıradan mesh gibi çizilir.

## Çizici
- **Palet:** `matris[j]`, bütün iskeletler için tek depolama tamponunda (`World` düzeni, 3x4 satır), **compute** ile üretilir: girdi `worlds` (zaten GPU'da) + değişmeyen kemik listesi `{slot, ters bağlama}`. Kemik listesi yalnız yapı ya da `skin_version` değişince kurulur. Palet yalnız dünya/yapı/iskelet değişen karede hesaplanır. CPU'da kemik başına iş yok.
- **Köşe:** harmanlanmış matris `W = Σ w_i · palet[taban + joint_i]`, `worlds[slot]`'un yerine geçer. Konum `W·p`. **Normal ve teğet three.js r188 gibi:** `W`'nin 3x3'ü ile çarpılır, ters-devrik/kofaktör YOK, sonra `frame.view` ve normalize (kaynak: `bench/web/node_modules/three/src/nodes/accessors/SkinningNode.js`; mesh dünya matrisi katı/eş ölçekli varsayılır). Çarpım sırası three.js'inkine yakın kalsın (`frame.view * W` sonra `p`), piksel eşliği ölçülecek.
- `VertexSkin` ayrı köşe tamponunda; iskeletsiz sahne ne bellek ne bağlama ne yeni shader bedeli öder (ext tamponu gibi tembel). İskeletsiz yolun ürettiği WGSL ve pipeline değişmesin ya da eşdeğer kalsın.
- **Gruplama:** aynı geometri + aynı malzeme sınıfı olan iskeletli mesh'ler tek örnekli çizim olur (500 kopya karakter = 1 çizim). Aynı malzemeyi hem iskeletli hem iskeletsiz mesh kullanabilir: sınıf anahtarına iskelet biti girmeli (düğüm düzeyinde). Kümeli yol iskeletlileri almaz (`Clustering::Always` dahil).
- **Gölge** (yönlü + nokta, maskeli dahil) ve **saydam** yol da iskeletli çizer.
- **Görünürlük:** iskeletli mesh'in küresi duruşla değişir. Geometri başına, kemik başına bağlama uzayında kapsayan küre (o kemikten ağırlık > 0 alan köşeler) CPU'da bir kez kurulur. Her karede dünya küresi = bütün etkili kemiklerin `palet[j]` ile taşınmış kürelerinin (yarıçap × en büyük eksen ölçeği) eksen hizalı kutu birleşimini kapsayan küre; doğruluğu `LeanAlgo/Anim.lean: blend_in_range`. Opak yol için GPU'da (compute, palet sonrası), saydam yolun CPU ayıklaması ve sıralaması için CPU'da yalnız saydam iskeletliler hesaplanır. Saydam sıralama anahtarı da bu kürenin merkezi olsun.
- Depolama tamponu sınırı: aşama başına 8 (`max_storage_buffers_per_shader_stage` varsayılanı); aşma.
- Dünya matrisleri dışında hiçbir şeyin değişmediği animasyon karesinde `RenderBundle` yeniden kaydedilmez, bağlama grupları yeniden kurulmaz, CPU'da O(düğüm) yeni iş yoktur.

## Yasak kalıplar
Kemik başına CPU matris çarpımı, karede ayırma, düğüm başına HashMap, iskelet başına ayrı tampon/bağlama grubu/çizim, her karede kemik listesi yüklemek.

## Testler (önce başarısız olduğunu gör)
Çekirdek: rastgele silme/taşıma/sıralama sonrası mesh–iskelet bağı ve joints doğru; silinmiş kemik. Çizici (`tests/skin.rs`): (1) iki kemikli bükülen şerit, CPU'da elle deforme edilmiş aynı geometriyle piksel eş (konum + normal, Standard ışıklı); (2) gölgede ve nokta ışığında aynı; (3) saydam ve maskeli, normal haritalı; (4) 50 kopya farklı duruşta tek çizim (`draw_calls`); (5) bağlama küresinin dışına çıkan duruş ekrandan silinmez, ekran dışındaki sayılmaz (`read_visible_count`); (6) aynı malzemeyi paylaşan iskeletli + sıradan mesh; (7) `set_skin`, kemiği yeniden bağlama, kemik silme; (8) yalnız kemik oynayan karede `bundle_recorded == false`; (9) `Clustering::Always` ile karışık sahne.

## Kabul
`cargo test -p rustgen-core -p rustgen-gltf -p rustgen-render`, `cargo clippy -p rustgen-core -p rustgen-gltf -p rustgen-render --all-targets -- -D warnings`, `cargo fmt --all --check` temiz. `CARGO_TARGET_DIR=target/astra nice -n 15 cargo ... -j 6` kullan. GPU görünmüyorsa SwiftShader/lavapipe'ta koş, hangisi olduğunu yaz.
Kod kısa ve düz; yorum yalnız neden gerektiğinde. Rapor: değişen dosyalar, komut sonuçları, bağın nasıl saklandığı, bilinen eksikler.
