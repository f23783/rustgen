use crate::{Geometry, Material};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Quat, Vec3};
use std::ops::Range;

/// Kuşaklı tutamaç: silinen düğümün tutamacı yeni düğümü göstermez.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId { pub(crate) index: u32, pub(crate) generation: u32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GeometryId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform { pub position: Vec3, pub rotation: Quat, pub scale: Vec3 }
impl Default for Transform { fn default() -> Self { Self { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE } } }
impl Transform { pub fn at(position: Vec3) -> Self { Self { position, ..Self::default() } } }

/// Dünya matrisinin 3 satırı (satır öncelikli 3x4), GPU düzeniyle birebir.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct World { pub rows: [[f32; 4]; 3] }

/// GPU düzeniyle birebir. Mesh olmayan düğümde `geometry == NONE`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq, Eq)]
pub struct MeshRef { pub geometry: u32, pub material: u32, /// 1 = görünür (ataları dahil)
    pub visible: u32, pub _pad: u32 }
pub const NONE: u32 = u32::MAX;

#[derive(Clone, Debug, PartialEq)]
pub enum Light { Ambient { color: Vec3, intensity: f32 }, /// `direction`: ışığa doğru
    Directional { color: Vec3, intensity: f32, direction: Vec3 }, Point { color: Vec3, intensity: f32, position: Vec3, distance: f32, decay: f32 } }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpdateStats { /// yeniden hesaplanan dünya matrisi sayısı
    pub recomputed: usize }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneError { StaleNode, Cycle }

#[derive(Default)]
pub struct Scene { pub background: Vec3, pub lights: Vec<Light> /* + özel alanlar */ }

impl Scene {
    pub fn new() -> Self { todo!() }
    pub fn with_capacity(nodes: usize) -> Self { todo!() }
    pub fn add_geometry(&mut self, g: Geometry) -> GeometryId { todo!() }
    pub fn add_material(&mut self, m: Material) -> MaterialId { todo!() }
    pub fn geometries(&self) -> &[Geometry] { todo!() }
    pub fn materials(&self) -> &[Material] { todo!() }
    /// `material_version`'ı artırır.
    pub fn material_mut(&mut self, id: MaterialId) -> &mut Material { todo!() }

    /// Panik: `parent` geçersizse.
    pub fn add_group(&mut self, parent: Option<NodeId>, t: Transform) -> NodeId { todo!() }
    pub fn add_mesh(&mut self, parent: Option<NodeId>, t: Transform, g: GeometryId, m: MaterialId) -> NodeId { todo!() }
    /// Alt ağacıyla birlikte siler; silinen düğüm sayısını döndürür.
    pub fn remove(&mut self, id: NodeId) -> Result<usize, SceneError> { todo!() }
    pub fn set_parent(&mut self, id: NodeId, parent: Option<NodeId>) -> Result<(), SceneError> { todo!() }
    pub fn set_visible(&mut self, id: NodeId, visible: bool) -> Result<(), SceneError> { todo!() }
    pub fn contains(&self, id: NodeId) -> bool { todo!() }

    /// Panik: geçersiz tutamaç. `_mut` düğümü kirli işaretler.
    pub fn transform(&self, id: NodeId) -> &Transform { todo!() }
    pub fn transform_mut(&mut self, id: NodeId) -> &mut Transform { todo!() }
    /// Toplu hızlı yol: `ids[i]` için `f(i, &mut transform)`; hepsi kirli olur.
    pub fn update_each(&mut self, ids: &[NodeId], f: impl FnMut(usize, &mut Transform)) { todo!() }

    /// Kirli düğümlerin ve altlarının dünya matrisini yeniler, `dirty_ranges`'i yazar. Kare başına bir kez.
    pub fn update(&mut self) -> UpdateStats { todo!() }
    /// Son `update` öncesindeki değere göre değil, son `update`'in yazdığı değere göre.
    pub fn world(&self, id: NodeId) -> Affine3A { todo!() }

    // --- çizici arayüzü: aşağıdaki diziler sıra (slot) ile dizinlenir, ebeveyn sırası < çocuk sırası ---
    pub fn len(&self) -> usize { todo!() }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn worlds(&self) -> &[World] { todo!() }
    pub fn mesh_refs(&self) -> &[MeshRef] { todo!() }
    /// Son `update`'in değiştirdiği slot aralıkları: artan, ayrık; arası 64 slottan yakın aralıklar birleşik.
    pub fn dirty_ranges(&self) -> &[Range<u32>] { todo!() }
    /// Düğüm ekleme/silme/taşıma, görünürlük ve geometri eklemede artar. Artınca çizici her şeyi yeniden yükler.
    pub fn structure_version(&self) -> u64 { todo!() }
    pub fn material_version(&self) -> u64 { todo!() }
}
