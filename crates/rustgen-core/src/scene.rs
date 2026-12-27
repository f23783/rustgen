use crate::{
    Backdrop, Environment, EnvironmentId, EnvironmentMap, Geometry, Material, Shadow, Skin, SkinId,
    Texture, TextureId,
};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Quat, Vec3};
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// Kuşaklı tutamaç: silinen düğümün tutamacı yeni düğümü göstermez.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    pub(crate) index: u32,
    pub(crate) generation: u32,
}
impl NodeId {
    /// Yaşayan düğümler arasında tek; düğüm silinince yeniden kullanılabilir.
    pub fn index(self) -> u32 {
        self.index
    }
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
    /// Alt iki bit `CAST` ve `RECEIVE`, üst bitler iskelet numarası + 1.
    pub flags: u32,
}
/// Düğüm gölge düşürür.
pub const CAST: u32 = 1;
/// Düğüm gölge alır.
pub const RECEIVE: u32 = 2;
pub const NONE: u32 = u32::MAX;

impl MeshRef {
    pub fn skin(&self) -> Option<SkinId> {
        (self.flags >> 2).checked_sub(1).map(SkinId)
    }
}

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
    moving: bool,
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
    geometries: Vec<Arc<Geometry>>,
    materials: Vec<Material>,
    skins: Vec<Skin>,
    skin_version: u64,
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
    visibility_dirty: bool,
    ranges: Vec<Range<u32>>,
    weights: crate::morph::Weights,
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
    pub fn add_geometry(&mut self, g: impl Into<Arc<Geometry>>) -> GeometryId {
        let id = GeometryId(self.geometries.len() as u32);
        self.geometries.push(g.into());
        self.geometry_version += 1;
        self.structure_version += 1;
        id
    }
    /// Numarayı koruyarak geometriyi değiştirir.
    pub fn set_geometry(&mut self, id: GeometryId, g: impl Into<Arc<Geometry>>) {
        self.geometries[id.0 as usize] = g.into();
        self.geometry_version += 1;
        self.structure_version += 1;
    }
    pub fn add_skin(&mut self, s: Skin) -> SkinId {
        assert_eq!(s.joints.len(), s.inverse_bind.len());
        assert!(self.skins.len() < (u32::MAX >> 2) as usize);
        let id = SkinId(self.skins.len() as u32);
        self.skins.push(s);
        self.skin_version += 1;
        id
    }
    pub fn set_skin(&mut self, id: SkinId, s: Skin) {
        assert_eq!(s.joints.len(), s.inverse_bind.len());
        self.skins[id.0 as usize] = s;
        self.skin_version += 1;
    }
    pub fn skins(&self) -> &[Skin] {
        &self.skins
    }
    pub fn skin_version(&self) -> u64 {
        self.skin_version
    }
    pub fn add_material(&mut self, m: Material) -> MaterialId {
        let id = MaterialId(self.materials.len() as u32);
        self.materials.push(m);
        self.material_version += 1;
        id
    }
    /// Renk ve veri olarak iki türlü okunan görüntü iki kez eklenmelidir.
    pub fn add_texture(&mut self, t: Texture) -> TextureId {
        let id = TextureId(self.textures.len() as u32);
        self.textures.push(t);
        self.texture_version += 1;
        id
    }
    /// Boyut, renk uzayı ve örnekleyici de değişebilir.
    pub fn set_texture(&mut self, id: TextureId, t: Texture) {
        self.textures[id.0 as usize] = t;
        self.texture_version += 1;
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
    pub fn geometries(&self) -> &[Arc<Geometry>] {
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

    /// Güncel `worlds` ve `mesh_refs` dizini. Yapı değişince yeniden alınmalıdır.
    pub fn slot(&self, id: NodeId) -> Result<usize, SceneError> {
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
            moving: false,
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

    /// Gruba dönüştürmek için her iki numarayı da NONE yapın.
    pub fn set_mesh(&mut self, id: NodeId, g: GeometryId, m: MaterialId) -> Result<(), SceneError> {
        let slot = self.slot(id)?;
        let mesh = &mut self.meshes[slot];
        if (mesh.geometry, mesh.material) != (g.0, m.0) {
            mesh.geometry = g.0;
            mesh.material = m.0;
            self.structure_version += 1;
        }
        Ok(())
    }

    /// Alt ağacıyla birlikte siler; silinen düğüm sayısını döndürür.
    pub fn remove(&mut self, id: NodeId) -> Result<usize, SceneError> {
        self.remove_many(&[id], |_| {})
    }

    /// Alt ağaçların birleşimini siler. Her silinen düğümü bir kez bildirir.
    pub fn remove_many(
        &mut self,
        ids: &[NodeId],
        mut removed: impl FnMut(NodeId),
    ) -> Result<usize, SceneError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let n = self.len();
        let mut remap = vec![0; n];
        for &id in ids {
            remap[self.slot(id)?] = NONE;
        }
        // İşlenmiş önekte NONE silinenleri, diğer değerler yeni slotları gösterir.
        let mut dst = 0;
        for src in 0..n {
            let mut node = self.slots[src];
            let handle = &mut self.handles[node.index as usize];
            if remap[src] == NONE || (node.parent != NONE && remap[node.parent as usize] == NONE) {
                remap[src] = NONE;
                removed(NodeId {
                    index: node.index,
                    generation: handle.generation,
                });
                handle.slot = NONE;
                self.weights.remove(node.index);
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
            remap[src] = handle.slot;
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
        self.set_parents(&[(id, parent)])
    }

    /// Son atama geçerlidir. Yalnız son durumda döngü aranır.
    pub fn set_parents(&mut self, moves: &[(NodeId, Option<NodeId>)]) -> Result<(), SceneError> {
        for &(id, parent) in moves {
            self.slot(id)?;
            if let Some(p) = parent {
                self.slot(p)?;
            }
        }
        let mut undo = Vec::with_capacity(moves.len());
        for &(id, parent) in moves {
            let slot = self.handles[id.index as usize].slot;
            let node = &mut self.slots[slot as usize];
            if !node.moving {
                undo.push((slot, node.parent));
                node.moving = true;
            }
            node.parent = parent.map_or(NONE, |p| self.handles[p.index as usize].slot);
        }
        undo.retain(|&(slot, old)| {
            let node = &mut self.slots[slot as usize];
            node.moving = false;
            node.parent != old
        });
        if undo.is_empty() {
            return Ok(());
        }
        let unordered = undo.iter().any(|&(slot, _)| {
            let p = self.slots[slot as usize].parent;
            p != NONE && p >= slot
        });
        let depths = if unordered {
            let Some(depths) = self.depths() else {
                for (slot, old) in undo {
                    self.slots[slot as usize].parent = old;
                }
                return Err(SceneError::Cycle);
            };
            Some(depths)
        } else {
            None
        };
        for (slot, _) in undo {
            self.mark_dirty(slot as usize);
        }
        if let Some(depths) = depths {
            self.sort_by_depth(depths);
        }
        self.visibility_dirty = true;
        self.structure_version += 1;
        Ok(())
    }

    fn depths(&self) -> Option<Vec<usize>> {
        const UNKNOWN: usize = usize::MAX;
        const ACTIVE: usize = UNKNOWN - 1;
        let mut depths = vec![UNKNOWN; self.len()];
        let mut path = Vec::new();
        for i in 0..self.len() {
            let mut p = i as u32;
            while p != NONE && depths[p as usize] == UNKNOWN {
                depths[p as usize] = ACTIVE;
                path.push(p);
                p = self.slots[p as usize].parent;
            }
            let mut depth = if p == NONE {
                0
            } else if depths[p as usize] == ACTIVE {
                return None;
            } else {
                depths[p as usize] + 1
            };
            while let Some(slot) = path.pop() {
                depths[slot as usize] = depth;
                depth += 1;
            }
        }
        Some(depths)
    }

    fn sort_by_depth(&mut self, mut dest: Vec<usize>) {
        let n = self.len();
        self.ranges.clear();
        let mut offsets = vec![0; n];
        for &d in &dest {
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
            self.visibility_dirty = true;
            self.structure_version += 1;
        }
        Ok(())
    }
    /// İskeletli geometride mesh'in kendi dünya matrisi köşe konumunu etkilemez.
    pub fn set_mesh_skin(&mut self, id: NodeId, skin: Option<SkinId>) -> Result<(), SceneError> {
        let slot = self.slot(id)?;
        let code = skin.map_or(0, |id| {
            assert!((id.0 as usize) < self.skins.len());
            (id.0 + 1) << 2
        });
        self.set_flags(slot, (self.meshes[slot].flags & (CAST | RECEIVE)) | code);
        Ok(())
    }
    pub fn mesh_skin(&self, id: NodeId) -> Option<SkinId> {
        self.meshes[self.slot(id).ok()?].skin()
    }
    /// Mesh'in `first`'ten başlayan morph ağırlıkları; yazılmamış ağırlık 0'dır. `update`'te geçerli olur.
    pub fn set_morph_weights(
        &mut self,
        id: NodeId,
        first: usize,
        weights: &[f32],
    ) -> Result<(), SceneError> {
        self.slot(id)?;
        self.weights.set(id, first, weights);
        Ok(())
    }
    /// Geometrideki hedef sayısından kısa ya da uzun olabilir.
    pub fn morph_weights(&self, id: NodeId) -> &[f32] {
        if self.contains(id) {
            self.weights.get(id)
        } else {
            &[]
        }
    }
    /// Düğümün gölge düşürmesi ve alması; three.js gibi ikisi de başta kapalıdır ve çocuklara geçmez.
    pub fn set_shadow(&mut self, id: NodeId, cast: bool, receive: bool) -> Result<(), SceneError> {
        let slot = self.slot(id)?;
        let flags = (cast as u32 * CAST) | (receive as u32 * RECEIVE);
        self.set_flags(slot, (self.meshes[slot].flags & !(CAST | RECEIVE)) | flags);
        Ok(())
    }
    fn set_flags(&mut self, slot: usize, flags: u32) {
        if self.meshes[slot].flags != flags {
            self.meshes[slot].flags = flags;
            self.structure_version += 1;
        }
    }
    /// Bütün düğümler, `mesh_refs` ile aynı sırada: ebeveyn çocuktan önce.
    pub fn nodes(&self) -> impl Iterator<Item = NodeId> {
        self.slots.iter().map(|s| self.id_at(s.index))
    }
    fn id_at(&self, index: u32) -> NodeId {
        NodeId {
            index,
            generation: self.handles[index as usize].generation,
        }
    }
    /// Panik: geçersiz tutamaç.
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.slots[self.slot(id).expect("geçersiz düğüm")].parent;
        (parent != NONE).then(|| self.id_at(self.slots[parent as usize].index))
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
        self.weights.update();
        if self.visibility_dirty {
            self.refresh_visibility();
            self.visibility_dirty = false;
        }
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
    /// Ata görünürlüğü yalnız `update()` sonrasında günceldir.
    pub fn mesh_refs(&self) -> &[MeshRef] {
        &self.meshes
    }
    /// `world_version`'ı artıran son `update`'in değiştirdiği slot aralıkları: artan, ayrık; arası 64 slottan yakın aralıklar birleşik.
    pub fn dirty_ranges(&self) -> &[Range<u32>] {
        &self.ranges
    }
    /// Düğüm ekleme/silme/taşıma, görünürlük, gölge bayrağı, mesh ve geometri değişikliklerinde artar. Artınca çizici her şeyi yeniden yükler.
    pub fn structure_version(&self) -> u64 {
        self.structure_version
    }
    /// Dünya matrisi değiştiren her `update`'te bir artar. Çizici bir adımdan fazla geride kaldıysa `dirty_ranges` yetmez.
    pub fn world_version(&self) -> u64 {
        self.world_version
    }
    /// Ağırlık değiştiren her `update`'te bir artar. Çizici bir adımdan fazla geride kaldıysa `changed_morphs` yetmez.
    pub fn morph_version(&self) -> u64 {
        self.weights.version()
    }
    /// `morph_version`'ı artıran son `update`'in ağırlığını değiştirdiği düğümler; sonradan silinmiş olabilirler.
    pub fn changed_morphs(&self) -> &[NodeId] {
        self.weights.changed()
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
