use crate::{
    buffers::{Buffers, GpuLight, Upload, grow, vertex_buffer},
    layout::{BLEND, Class, Layout, Variant},
    textures::Textures,
};
use rustgen_core::{Alpha, Geometry, Light, Scene, Vertex, VertexExt, World};
use std::{collections::HashMap, sync::Arc};
use wgpu::util::DrawIndexedIndirectArgs as Draw;

#[derive(Default)]
pub struct Changes {
    pub structure: bool,
    pub world: bool,
    pub morph: bool,
    pub materials: bool,
    pub textures: bool,
    pub lights: bool,
    pub refresh: bool,
    pub fallback: bool,
}

#[derive(Default)]
pub struct SceneCache {
    pub layout: Layout,
    pub skin: crate::skin::Data,
    skin_version: u64,
    morph_version: u64,
    pub clusters: crate::clustered::State,
    pub clustering: crate::Clustering,
    pub regroup: bool,
    identity: Option<u64>,
    structure_version: u64,
    geometry_version: u64,
    geometries: Vec<Arc<Geometry>>,
    texture_version: u64,
    ext_ready: bool,
    world_version: u64,
    material_version: u64,
    pub classes: Vec<Class>,
    pub by_key: Vec<Class>,
    keys: Vec<usize>,
    packed: Vec<[f32; 4]>,
    pub textures: Textures,
    pub geometry_draws: Vec<Draw>,
    spheres: Vec<[f32; 4]>,
    pub has_shadows: bool,
    lights: Vec<Light>,
    packed_lights: Vec<GpuLight>,
}

impl SceneCache {
    fn geometry(&mut self, scene: &Scene, b: &mut Buffers, upload: &mut Upload<'_>) {
        let geometries = scene.geometries();
        if self
            .geometries
            .iter()
            .zip(geometries)
            .any(|(old, new)| !Arc::ptr_eq(old, new))
        {
            self.clusters.clear();
        }
        geometries.clone_into(&mut self.geometries);
        self.geometry_draws.clear();
        self.spheres.clear();
        let mut vertex = 0;
        let mut index = 0;
        for g in scene.geometries() {
            self.spheres.push(g.sphere);
            self.geometry_draws.push(Draw {
                index_count: g.indices.len() as u32,
                instance_count: 0,
                first_index: index,
                base_vertex: vertex,
                first_instance: 0,
            });
            vertex += g.vertices.len() as i32;
            index += g.indices.len() as u32;
        }
        let stride = size_of::<Vertex>() as u64;
        grow(upload.device, &mut b.vertices, vertex as u64 * stride);
        grow(upload.device, &mut b.indices, index as u64 * 4);
        for (g, draw) in scene.geometries().iter().zip(&self.geometry_draws) {
            upload.write(&b.vertices, draw.base_vertex as u64 * stride, &g.vertices);
            upload.write(&b.indices, draw.first_index as u64 * 4, &g.indices);
        }
        upload.replace(&mut b.geometries, &self.spheres);
        self.skin.invalidate_geometry();
    }

    fn extensions(&mut self, scene: &Scene, b: &mut Buffers, upload: &mut Upload<'_>) {
        let stride = size_of::<VertexExt>() as u64;
        let count = scene
            .geometries()
            .iter()
            .map(|g| g.vertices.len() as u64)
            .sum::<u64>();
        let buffer = vertex_buffer(upload.device, &mut b.ext, count * stride);
        let mut defaults = Vec::new();
        for (g, draw) in scene.geometries().iter().zip(&self.geometry_draws) {
            let data = if g.ext.is_empty() {
                defaults.resize(g.vertices.len(), VertexExt::default());
                &defaults
            } else {
                &g.ext
            };
            upload.write(buffer, draw.base_vertex as u64 * stride, data);
        }
        self.ext_ready = true;
    }

    fn materials(
        &mut self,
        scene: &Scene,
        b: &mut Buffers,
        layout: &wgpu::BindGroupLayout,
        upload: &mut Upload<'_>,
    ) -> (bool, bool) {
        // The first two vec4s per material stay compact for plain scenes.
        // Optional parameter and map tables follow, indexed by the same material id.
        let materials = scene.materials();
        let n = materials.len();
        let mut ids = HashMap::new();
        let mut regroup = false;
        let mut membership = false;
        self.keys.clear();
        self.packed.clear();
        let mut params = false;
        let mut mapped = false;
        for (id, m) in materials.iter().enumerate() {
            let variant = Variant::new(m);
            let set = self.textures.set(upload.device, layout, m.maps());
            let class = Class { variant, set };
            params |= variant.mask || variant.blend || set.is_some();
            mapped |= set.is_some();
            let next = ids.len();
            let key = *ids.entry(class).or_insert(next);
            self.keys
                .push(if variant.blend { key | BLEND } else { key });
            if id < self.classes.len() {
                regroup |= self.classes[id] != class;
                membership |= self.classes[id].variant.blend != variant.blend;
                self.classes[id] = class;
            } else {
                self.classes.push(class);
            }
            self.packed.push(m.color.extend(m.roughness).to_array());
            self.packed.push(m.emissive.extend(m.metalness).to_array());
        }
        self.classes.truncate(n);
        self.by_key.resize_with(ids.len(), || self.classes[0]);
        for (class, key) in ids {
            self.by_key[key] = class;
        }
        if params {
            for m in materials {
                let cutoff = if let Alpha::Mask(t) = m.alpha { t } else { 0. };
                self.packed.push([
                    m.normal_scale[0],
                    m.normal_scale[1],
                    m.occlusion_strength,
                    m.opacity,
                ]);
                self.packed.push([cutoff, 0., 0., 0.]);
            }
        }
        if mapped {
            for m in materials {
                for map in m.maps() {
                    if let Some(map) = map {
                        let [[a, b, c], [d, e, f]] = map.transform;
                        self.packed.push([a, b, c, self.textures.layer(map)]);
                        self.packed.push([d, e, f, map.uv_set as f32]);
                    } else {
                        self.packed.extend([[0.; 4]; 2]);
                    }
                }
            }
        }
        upload.replace(&mut b.materials, &self.packed);
        (regroup, membership)
    }

    pub fn restore_main(&mut self, scene: &Scene, b: &mut Buffers, upload: &mut Upload<'_>) {
        self.clusters.clear();
        self.layout.group(
            self.skin.refs(scene),
            &self.keys,
            &self.geometry_draws,
            false,
            scene.geometries(),
        );
        upload.rebind |= b.batches.update(&self.layout, 1, upload);
    }

    pub fn sync(
        &mut self,
        scene: &Scene,
        b: &mut Buffers,
        layout: &wgpu::BindGroupLayout,
        upload: &mut Upload<'_>,
    ) -> Changes {
        let fresh = self.identity.replace(scene.id()) != Some(scene.id());
        let geometry = fresh || self.geometry_version != scene.geometry_version();
        let changed = geometry || self.structure_version != scene.structure_version();
        let world = self.world_version != scene.world_version();
        let textures = fresh || self.texture_version != scene.texture_version();
        let lights = scene.lights != self.lights;
        let forced = std::mem::take(&mut self.regroup);
        let mut regroup = changed || forced;
        let mut fallback = false;
        let mut membership = changed;
        let mut record = false;
        if fresh {
            self.textures = Textures::default();
            self.geometries.clear();
            self.clusters.clear();
        }
        if geometry {
            let old = (b.vertices.size(), b.indices.size());
            self.geometry(scene, b, upload);
            record |= old != (b.vertices.size(), b.indices.size());
            self.geometry_version = scene.geometry_version();
            self.ext_ready = false;
        }
        let mut moved = false;
        if textures {
            let (relocated, refresh) = self.textures.sync(scene.textures(), layout, upload);
            moved = relocated;
            record |= refresh;
            self.texture_version = scene.texture_version();
        }
        let materials = fresh || moved || self.material_version != scene.material_version();
        let skin_changed = changed || self.skin_version != scene.skin_version();
        if changed {
            upload.replace(&mut b.worlds, scene.worlds());
            self.structure_version = scene.structure_version();
        } else if scene.world_version() > self.world_version + 1 {
            upload.write(&b.worlds, 0, scene.worlds());
        } else if scene.world_version() != self.world_version {
            for r in scene.dirty_ranges() {
                upload.write(
                    &b.worlds,
                    u64::from(r.start) * size_of::<World>() as u64,
                    &scene.worlds()[r.start as usize..r.end as usize],
                );
            }
        }
        let morph = crate::morph::sync(
            &mut b.morph,
            scene,
            &self.geometry_draws,
            geometry,
            changed,
            self.morph_version,
            upload,
        );
        self.morph_version = scene.morph_version();
        if skin_changed {
            self.skin.sync(
                scene,
                b,
                upload,
                changed,
                &self.geometry_draws,
                &self.spheres,
            );
            self.skin_version = scene.skin_version();
            record |= b.skin.is_some();
        }
        self.world_version = scene.world_version();
        if materials {
            let (classes_changed, blend_changed) = self.materials(scene, b, layout, upload);
            regroup |= classes_changed;
            membership |= blend_changed;
            self.material_version = scene.material_version();
        }
        if regroup {
            if !self.ext_ready && self.classes.iter().any(|c| c.variant.ext) {
                let old = b.ext.as_ref().map(wgpu::Buffer::size);
                self.extensions(scene, b, upload);
                record |= old != b.ext.as_ref().map(wgpu::Buffer::size);
            }
            self.layout.group(
                self.skin.refs(scene),
                &self.keys,
                &self.geometry_draws,
                membership,
                scene.geometries(),
            );
            fallback = !self.clusters.group(
                scene,
                &mut self.layout,
                self.clustering,
                |key| self.by_key[key].variant.ext,
                upload,
            );
            if fallback {
                self.clusters.clear();
            }
            upload.rebind |= b.batches.update(&self.layout, 1, upload);
        }
        if lights {
            self.has_shadows = scene.lights.iter().any(|l| l.shadow().is_some());
            self.lights.clone_from(&scene.lights);
            self.packed_lights.clear();
            self.packed_lights
                .extend(scene.lights.iter().map(GpuLight::from));
            upload.replace(&mut b.lights, &self.packed_lights);
        }
        Changes {
            morph,
            structure: changed || forced || fallback || moved,
            textures,
            fallback,
            world: world || (skin_changed && b.skin.is_some()),
            materials,
            lights,
            refresh: record || regroup || upload.rebind,
        }
    }
}
