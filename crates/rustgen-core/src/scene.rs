use crate::{
    Backdrop, Environment, EnvironmentId, EnvironmentMap, Geometry, Material, Shadow, Texture,
    TextureId,
};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Quat, Vec3};
use std::{
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
};

/// Kuşaklı tutamaç: silinen düğümün tutamacı yeni düğümü göstermez.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    pub(crate) index: u32,
    pub(crate) generation: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GeometryId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}
impl Transform {
    pub fn at(position: Vec3) -> Self {
        Self {
            position,
            ..Self::default()
        }
    }
}

/// Dünya matrisinin 3 satırı (satır öncelikli 3x4), GPU düzeniyle birebir.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct World {
    pub rows: [[f32; 4]; 3],
}

/// GPU düzeniyle birebir. Mesh olmayan düğümde `geometry == NONE`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq, Eq)]
pub struct MeshRef {
    pub geometry: u32,
    pub material: u32,
    /// 1 = görünür (ataları dahil)
    pub visible: u32,
    /// `CAST` ve `RECEIVE` bitleri
    pub flags: u32,
}
/// Düğüm gölge düşürür.
pub const CAST: u32 = 1;
/// Düğüm gölge alır.
pub const RECEIVE: u32 = 2;
pub const NONE: u32 = u32::MAX;

#[derive(Clone, Debug, PartialEq)]
pub enum Light {
    Ambient {
        color: Vec3,
        intensity: f32,
    },
    /// `direction`: ışığa doğru
    Directional {
        color: Vec3,
        intensity: f32,
        direction: Vec3,
        shadow: Option<Shadow>,
    },
    Point {
        color: Vec3,
        intensity: f32,
        position: Vec3,
        distance: f32,
        decay: f32,
        shadow: Option<Shadow>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpdateStats {
    /// yeniden hesaplanan dünya matrisi sayısı
    pub recomputed: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneError {
    StaleNode,
    Cycle,
}

impl World {
    fn local(t: &Transform) -> Self {
        let [x, y, z, w] = t.rotation.to_array();
        let [sx, sy, sz] = t.scale.to_array();
        let [tx, ty, tz] = t.position.to_array();
        let (x2, y2, z2) = (x + x, y + y, z + z);
        let (xx, xy, xz) = (x * x2, x * y2, x * z2);
        let (yy, yz, zz) = (y * y2, y * z2, z * z2);
        let (wx, wy, wz) = (w * x2, w * y2, w * z2);
        Self {
            rows: [
                [(1.0 - (yy + zz)) * sx, (xy - wz) * sy, (xz + wy) * sz, tx],
                [(xy + wz) * sx, (1.0 - (xx + zz)) * sy, (yz - wx) * sz, ty],
                [(xz - wy) * sx, (yz + wx) * sy, (1.0 - (xx + yy)) * sz, tz],
            ],
        }
    }

    fn compose(&self, local: Self) -> Self {
        use glam::Vec4;
        let [x, y, z] = local.rows.map(Vec4::from_array);
        Self {
            rows: self.rows.map(|[a, b, c, d]| {
                let mut row = x * a + y * b + z * c;
                row.w += d;
                row.to_array()
            }),
        }
    }
}

struct Handle {
    generation: u32,
    slot: u32,
}

#[derive(Clone, Copy)]
struct Slot {
    parent: u32,
    index: u32,
    visible: bool,
}

/// Her sahneye ayrı numara. Bellek adresi kimlik olamaz: aynı değişkene yeni sahne konabilir.
struct SceneId(u64);
impl Default for SceneId {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Default)]
pub struct Scene {
    id: SceneId,
    pub background: Vec3,
    /// Doluysa `background` rengi yerine bu harita görünür.
    pub backdrop: Option<Backdrop>,
    pub environment: Option<Environment>,
    pub lights: Vec<Light>,
    geometries: Vec<Geometry>,
    materials: Vec<Material>,
    textures: Vec<Texture>,
    environments: Vec<EnvironmentMap>,
    geometry_version: u64,
    texture_version: u64,
    structure_version: u64,
    material_version: u64,
    world_version: u64,
    handles: Vec<Handle>,
    free: Vec<u32>,
    slots: Vec<Slot>,
    transforms: Vec<Transform>,
    worlds: Vec<World>,
    meshes: Vec<MeshRef>,
    dirty: Vec<bool>,
    dirty_count: usize,
    ranges: Vec<Range<u32>>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_capacity(nodes: usize) -> Self {
        Self {
            handles: Vec::with_capacity(nodes),
            slots: Vec::with_capacity(nodes),
            transforms: Vec::with_capacity(nodes),
            worlds: Vec::with_capacity(nodes),
            meshes: Vec::with_capacity(nodes),
            dirty: Vec::with_capacity(nodes),
            ranges: Vec::with_capacity(nodes.div_ceil(65)),
            ..Self::default()
        }
    }
    pub fn add_geometry(&mut self, g: Geometry) -> GeometryId {
        let id = GeometryId(self.geometries.len() as u32);
        self.geometries.push(g);
        self.geometry_version += 1;
        self.structure_version += 1;
        id
    }
    pub fn add_material(&mut self, m: Material) -> MaterialId {
        let id = MaterialId(self.materials.len() as u32);
        self.materials.push(m);
        self.material_version += 1;
        id
    }
    /// Yeni doku yalnız eklenir. Renk ve veri olarak iki türlü okunan görüntü iki kez eklenmelidir.
    pub fn add_texture(&mut self, t: Texture) -> TextureId {
        let id = TextureId(self.textures.len() as u32);
        self.textures.push(t);
        self.texture_version += 1;
        id
    }
    /// Haritalar yalnız eklenir; numara hep aynı haritayı gösterir. Çizici bir haritayı ilk kullanıldığı karede süzer.
    pub fn add_environment(&mut self, map: EnvironmentMap) -> EnvironmentId {
        let id = EnvironmentId(self.environments.len() as u32);
        self.environments.push(map);
        id
    }
    pub fn environments(&self) -> &[EnvironmentMap] {
        &self.environments
    }
    pub fn textures(&self) -> &[Texture] {
        &self.textures
    }
    pub fn geometries(&self) -> &[Geometry] {
        &self.geometries
    }
    pub fn materials(&self) -> &[Material] {
        &self.materials
    }
    /// `material_version`'ı artırır.
    pub fn material_mut(&mut self, id: MaterialId) -> &mut Material {
        let m = &mut self.materials[id.0 as usize];
        self.material_version += 1;
        m
    }

    fn slot(&self, id: NodeId) -> Result<usize, SceneError> {
        self.handles
            .get(id.index as usize)
            .filter(|h| h.slot != NONE && h.generation == id.generation)
            .map(|h| h.slot as usize)
            .ok_or(SceneError::StaleNode)
    }

    /// Panik: `parent` geçersizse.
    pub fn add_group(&mut self, parent: Option<NodeId>, t: Transform) -> NodeId {
        self.add_mesh(parent, t, GeometryId(NONE), MaterialId(NONE))
    }
    pub fn add_mesh(
        &mut self,
        parent: Option<NodeId>,
        t: Transform,
        g: GeometryId,
        m: MaterialId,
    ) -> NodeId {
        let parent = parent.map_or(NONE, |id| self.slot(id).expect("geçersiz ebeveyn") as u32);
        let visible = self.parent_visible(parent);
        let slot = self.len() as u32;
        let index = self.free.pop().unwrap_or_else(|| {
            let index = self.handles.len() as u32;
            self.handles.push(Handle {
                generation: 0,
                slot,
            });
            index
        });
        let handle = &mut self.handles[index as usize];
        handle.slot = slot;
        let id = NodeId {
            index,
            generation: handle.generation,
        };
        self.slots.push(Slot {
            parent,
            index,
            visible: true,
        });
        self.transforms.push(t);
        self.worlds.push(World {
            rows: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]],
        });
        self.meshes.push(MeshRef {
            geometry: g.0,
            material: m.0,
            visible,
            flags: 0,
        });
        self.dirty.push(true);
        self.dirty_count += 1;
        // En sık durumda her 65 slot için bir aralık açılır. update ayırma yapmaz.
        let needed = self.len().div_ceil(65);
        if self.ranges.capacity() < needed {
            self.ranges.reserve(needed - self.ranges.len());
        }
        self.structure_version += 1;
        id
    }

    /// Alt ağacıyla birlikte siler; silinen düğüm sayısını döndürür.
    pub fn remove(&mut self, id: NodeId) -> Result<usize, SceneError> {
        let root = self.slot(id)?;
        let n = self.len();
        // Eski ebeveynin yeni slotu NONE ise bu dal da silinir.
        let mut remap = Vec::with_capacity(n);
        let mut dst = 0;
        for src in 0..n {
            let mut node = self.slots[src];
            let handle = &mut self.handles[node.index as usize];
            if src == root || (node.parent != NONE && remap[node.parent as usize] == NONE) {
                remap.push(NONE);
                handle.slot = NONE;
                if let Some(next) = handle.generation.checked_add(1) {
                    handle.generation = next;
                    self.free.push(node.index);
                }
                self.dirty_count -= self.dirty[src] as usize;
                continue;
            }
            if node.parent != NONE {
                node.parent = remap[node.parent as usize];
            }
            handle.slot = dst as u32;
            remap.push(handle.slot);
            if dst != src {
                self.slots[dst] = node;
                self.transforms[dst] = self.transforms[src];
                self.worlds[dst] = self.worlds[src];
                self.meshes[dst] = self.meshes[src];
                self.dirty[dst] = self.dirty[src];
            }
            dst += 1;
        }
        self.slots.truncate(dst);
        self.transforms.truncate(dst);
        self.worlds.truncate(dst);
        self.meshes.truncate(dst);
        self.dirty.truncate(dst);
        self.ranges.clear(); // slotlar kaydı, eski aralıklar geçersiz
        self.structure_version += 1;
        Ok(n - dst)
    }

    pub fn set_parent(&mut self, id: NodeId, parent: Option<NodeId>) -> Result<(), SceneError> {
        let slot = self.slot(id)?;
        let parent = parent
            .map(|p| self.slot(p))
            .transpose()?
            .map_or(NONE, |p| p as u32);
        if self.slots[slot].parent == parent {
            return Ok(());
        }
        let mut ancestor = parent;
        let mut depth = 0;
        while ancestor != NONE {
            if ancestor as usize == slot {
                return Err(SceneError::Cycle);
            }
            ancestor = self.slots[ancestor as usize].parent;
            depth += 1;
        }
        let visible = self.slots[slot].visible as u32 & self.parent_visible(parent);
        let visibility_changed = visible != self.meshes[slot].visible;
        self.slots[slot].parent = parent;
        self.mark_dirty(slot);
        if parent != NONE && parent as usize > slot {
            self.sort_by_depth(slot, depth);
        }
        if visibility_changed {
            self.refresh_visibility();
        }
        self.structure_version += 1;
        Ok(())
    }

    fn sort_by_depth(&mut self, moved: usize, depth: usize) {
        let n = self.len();
        self.ranges.clear(); // slotlar kayacak, eski aralıklar geçersiz
        let mut dest = vec![0; n];
        let mut offsets = vec![0; n];
        // Ebeveyni daha ileride olan tek düğümün derinliği döngü denetiminden biliniyor.
        for (i, node) in self.slots.iter().enumerate() {
            let d = if i == moved {
                depth
            } else if node.parent == NONE {
                0
            } else {
                dest[node.parent as usize] + 1
            };
            dest[i] = d;
            offsets[d] += 1;
        }
        let mut start = 0;
        for count in &mut offsets {
            let size = *count;
            *count = start;
            start += size;
        }
        // Eşit derinlikteki düğümlere eski sıralarıyla yer ver.
        for d in &mut dest {
            let next = &mut offsets[*d];
            *d = *next;
            *next += 1;
        }
        for (i, node) in self.slots.iter_mut().enumerate() {
            self.handles[node.index as usize].slot = dest[i] as u32;
            if node.parent != NONE {
                node.parent = dest[node.parent as usize] as u32;
            }
        }
        for i in 0..n {
            while dest[i] != i {
                let j = dest[i];
                self.slots.swap(i, j);
                self.transforms.swap(i, j);
                self.worlds.swap(i, j);
                self.meshes.swap(i, j);
                self.dirty.swap(i, j);
                dest.swap(i, j);
            }
        }
    }

    fn parent_visible(&self, parent: u32) -> u32 {
        if parent == NONE {
            1
        } else {
            self.meshes[parent as usize].visible
        }
    }
    fn refresh_visibility(&mut self) {
        for (i, node) in self.slots.iter().enumerate() {
            self.meshes[i].visible = node.visible as u32 & self.parent_visible(node.parent);
        }
    }
    pub fn set_visible(&mut self, id: NodeId, visible: bool) -> Result<(), SceneError> {
        let slot = self.slot(id)?;
        if self.slots[slot].visible != visible {
            self.slots[slot].visible = visible;
            self.refresh_visibility();
            self.structure_version += 1;
        }
        Ok(())
    }
    /// Düğümün gölge düşürmesi ve alması; three.js gibi ikisi de başta kapalıdır ve çocuklara geçmez.
    pub fn set_shadow(&mut self, id: NodeId, cast: bool, receive: bool) -> Result<(), SceneError> {
        let slot = self.slot(id)?;
        let flags = (cast as u32 * CAST) | (receive as u32 * RECEIVE);
        if self.meshes[slot].flags != flags {
            self.meshes[slot].flags = flags;
            self.structure_version += 1;
        }
        Ok(())
    }
    pub fn contains(&self, id: NodeId) -> bool {
        self.slot(id).is_ok()
    }

    fn mark_dirty(&mut self, slot: usize) {
        if !self.dirty[slot] {
            self.dirty[slot] = true;
            self.dirty_count += 1;
        }
    }
    /// Panik: geçersiz tutamaç. `_mut` düğümü kirli işaretler.
    pub fn transform(&self, id: NodeId) -> &Transform {
        &self.transforms[self.slot(id).expect("geçersiz düğüm")]
    }
    pub fn transform_mut(&mut self, id: NodeId) -> &mut Transform {
        let slot = self.slot(id).expect("geçersiz düğüm");
        self.mark_dirty(slot);
        &mut self.transforms[slot]
    }
    /// Toplu hızlı yol: `ids[i]` için `f(i, &mut transform)`; hepsi kirli olur.
    pub fn update_each(&mut self, ids: &[NodeId], f: impl FnMut(usize, &mut Transform)) {
        let mut f = f;
        for (i, &id) in ids.iter().enumerate() {
            f(i, self.transform_mut(id));
        }
    }

    /// Kirli düğümlerin ve altlarının dünya matrisini yeniler, `dirty_ranges`'i yazar. Kare başına bir kez.
    pub fn update(&mut self) -> UpdateStats {
        if self.dirty_count == 0 {
            return UpdateStats::default();
        }
        self.ranges.clear();
        self.world_version += 1;
        let mut recomputed = 0;
        for (i, node) in self.slots.iter().enumerate() {
            let parent = node.parent;
            // İşlenmiş önekte dirty artık "etkilendi" anlamına gelir.
            if !self.dirty[i] {
                if parent == NONE || !self.dirty[parent as usize] {
                    continue;
                }
                self.dirty[i] = true;
            }
            let local = World::local(&self.transforms[i]);
            self.worlds[i] = if parent == NONE {
                local
            } else {
                self.worlds[parent as usize].compose(local)
            };
            recomputed += 1;
            let slot = i as u32;
            match self.ranges.last_mut() {
                Some(last) if slot - last.end < 64 => last.end = slot + 1,
                _ => self.ranges.push(slot..slot + 1),
            }
        }
        self.dirty.fill(false);
        self.dirty_count = 0;
        UpdateStats { recomputed }
    }
    /// Son `update` öncesindeki değere göre değil, son `update`'in yazdığı değere göre.
    pub fn world(&self, id: NodeId) -> Affine3A {
        let [a, b, c] = self.worlds[self.slot(id).expect("geçersiz düğüm")].rows;
        Affine3A::from_cols_array(&[
            a[0], b[0], c[0], a[1], b[1], c[1], a[2], b[2], c[2], a[3], b[3], c[3],
        ])
    }

    /// Süreç boyunca tek. Sürüm sayaçları yalnız aynı kimlikte karşılaştırılabilir.
    pub fn id(&self) -> u64 {
        self.id.0
    }

    // --- çizici arayüzü: aşağıdaki diziler sıra (slot) ile dizinlenir, ebeveyn sırası < çocuk sırası ---
    pub fn len(&self) -> usize {
        self.slots.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn worlds(&self) -> &[World] {
        &self.worlds
    }
    pub fn mesh_refs(&self) -> &[MeshRef] {
        &self.meshes
    }
    /// `world_version`'ı artıran son `update`'in değiştirdiği slot aralıkları: artan, ayrık; arası 64 slottan yakın aralıklar birleşik.
    pub fn dirty_ranges(&self) -> &[Range<u32>] {
        &self.ranges
    }
    /// Düğüm ekleme/silme/taşıma, görünürlük, gölge bayrağı ve geometri eklemede artar. Artınca çizici her şeyi yeniden yükler.
    pub fn structure_version(&self) -> u64 {
        self.structure_version
    }
    /// Dünya matrisi değiştiren her `update`'te bir artar. Çizici bir adımdan fazla geride kaldıysa `dirty_ranges` yetmez.
    pub fn world_version(&self) -> u64 {
        self.world_version
    }
    pub fn geometry_version(&self) -> u64 {
        self.geometry_version
    }
    pub fn texture_version(&self) -> u64 {
        self.texture_version
    }
    pub fn material_version(&self) -> u64 {
        self.material_version
    }
}

#[cfg(test)]
mod tests;
