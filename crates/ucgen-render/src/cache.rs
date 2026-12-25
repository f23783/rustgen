use crate::{
    buffers::{Buffers, GpuLight, Surface, Upload, grow},
    layout::{Layout, variant},
};
use ucgen_core::{Light, Scene, Vertex, World};
use wgpu::util::DrawIndexedIndirectArgs as Draw;

#[derive(Default)]
pub struct SceneCache {
    pub layout: Layout,
    structure: Option<(usize, u64)>,
    world_version: u64,
    material_version: u64,
    variants: Vec<usize>,
    materials: Vec<Surface>,
    geometry_draws: Vec<Draw>,
    spheres: Vec<[f32; 4]>,
    lights: Vec<Light>,
    packed_lights: Vec<GpuLight>,
}

impl SceneCache {
    fn geometry(&mut self, scene: &Scene, b: &mut Buffers, upload: &mut Upload<'_>) {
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
    }

    pub fn sync(&mut self, scene: &Scene, b: &mut Buffers, upload: &mut Upload<'_>) {
        // Versions are local to a scene.
        let structure = (scene.worlds().as_ptr() as usize, scene.structure_version());
        let changed = self.structure != Some(structure);
        let mut regroup = changed;
        if changed {
            self.geometry(scene, b, upload);
            upload.replace(&mut b.worlds, scene.worlds());
            upload.replace(&mut b.meshes, scene.mesh_refs());
            self.structure = Some(structure);
        } else if scene.world_version() > self.world_version + 1 {
            // More than one update since the last draw: the ranges cover only the newest.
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
        self.world_version = scene.world_version();

        if changed || self.material_version != scene.material_version() {
            self.materials.clear();
            let old_len = self.variants.len();
            self.variants.resize(scene.materials().len(), 0);
            for (i, m) in scene.materials().iter().enumerate() {
                let key = variant(m.shading, m.side);
                regroup |= i < old_len && self.variants[i] != key;
                self.variants[i] = key;
                self.materials.push(Surface::from(m));
            }
            upload.replace(&mut b.materials, &self.materials);
            self.material_version = scene.material_version();
        }
        if regroup {
            self.layout
                .rebuild(scene.mesh_refs(), &self.variants, &self.geometry_draws);
            upload.replace(&mut b.node_batch, &self.layout.node_batch);
            upload.replace(&mut b.batch_base, &self.layout.bases);
            upload.replace(&mut b.reset, &self.layout.draws);
            upload.rebind |= grow(
                upload.device,
                &mut b.indirect,
                self.layout.draws.len() as u64 * size_of::<Draw>() as u64,
            );
            upload.rebind |= grow(upload.device, &mut b.visible, scene.len() as u64 * 4);
        }

        if scene.lights != self.lights {
            self.lights.clone_from(&scene.lights);
            self.packed_lights.clear();
            self.packed_lights
                .extend(scene.lights.iter().map(GpuLight::from));
            upload.replace(&mut b.lights, &self.packed_lights);
        }
    }
}
