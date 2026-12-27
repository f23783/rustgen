use crate::{
    buffers::{Buffers, Upload, create_buffer, grow, vertex_buffer},
    dispatch_size,
    pipeline::buffer,
};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Vec3};
use rustgen_core::{Geometry, MeshRef, NONE, Scene, Skin, VertexSkin, World};
use std::ops::Range;
use wgpu::{self as gpu, Buffer, BufferUsages as Usage, util::DrawIndexedIndirectArgs as Draw};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Joint {
    inverse: World,
    slot: u32,
    padding: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Sphere {
    center: [f32; 3],
    radius: f32,
    joint: u32,
    padding: [u32; 3],
}

fn influences(g: &Geometry) -> impl Iterator<Item = (usize, Vec3)> + '_ {
    g.vertices.iter().zip(&g.skin).flat_map(|(v, skin)| {
        skin.joints
            .into_iter()
            .zip(skin.weights)
            .filter_map(move |(j, w)| (w > 0.).then_some((j as usize, Vec3::from(v.position))))
    })
}

fn spheres(g: &Geometry, out: &mut Vec<Sphere>) {
    if g.skin.is_empty() {
        return;
    }
    assert_eq!(g.skin.len(), g.vertices.len());
    let mut boxes = Vec::new();
    for (j, p) in influences(g) {
        if boxes.len() <= j {
            boxes.resize(j + 1, (Vec3::INFINITY, Vec3::NEG_INFINITY));
        }
        let (lo, hi) = &mut boxes[j];
        *lo = lo.min(p);
        *hi = hi.max(p);
    }
    let mut radii = vec![0f32; boxes.len()];
    for (j, p) in influences(g) {
        let (lo, hi) = boxes[j];
        radii[j] = radii[j].max(p.distance_squared((lo + hi) * 0.5));
    }
    for (j, (lo, hi)) in boxes.into_iter().enumerate() {
        if lo.x <= hi.x {
            out.push(Sphere {
                center: ((lo + hi) * 0.5).to_array(),
                radius: radii[j].sqrt(),
                joint: j as u32,
                padding: [0; 3],
            });
        }
    }
}

#[derive(Default)]
pub struct Data {
    meshes: Vec<MeshRef>,
    ranges: Vec<Range<u32>>,
    spheres: Vec<Sphere>,
    uploaded: Option<Buffer>,
}

impl Data {
    pub fn invalidate_geometry(&mut self) {
        self.ranges.clear();
        self.spheres.clear();
        if let Some(old) = self.uploaded.take() {
            old.destroy();
        }
    }

    fn geometry(
        &mut self,
        scene: &Scene,
        draws: &[Draw],
        b: &mut Buffers,
        upload: &mut Upload<'_>,
    ) {
        let stride = size_of::<VertexSkin>() as u64;
        let (g, d) = scene
            .geometries()
            .iter()
            .zip(draws)
            .rfind(|(g, _)| !g.skin.is_empty())
            .unwrap();
        let vertices = vertex_buffer(
            upload.device,
            &mut b.weights,
            (d.base_vertex as u64 + g.vertices.len() as u64) * stride,
        );
        for (g, d) in scene.geometries().iter().zip(draws) {
            let start = self.spheres.len() as u32;
            spheres(g, &mut self.spheres);
            self.ranges.push(start..self.spheres.len() as u32);
            upload.write(vertices, d.base_vertex as u64 * stride, &g.skin);
        }
        self.uploaded = Some(storage(upload, "joint spheres", &self.spheres));
    }

    pub fn sync(
        &mut self,
        scene: &Scene,
        b: &mut Buffers,
        upload: &mut Upload<'_>,
        structure: bool,
        draws: &[Draw],
        local: &[[f32; 4]],
    ) {
        if structure {
            self.meshes.clear();
            let mut jobs = Vec::new();
            if !scene.skins().is_empty() {
                for (slot, m) in scene.mesh_refs().iter().enumerate() {
                    let Some(skin) = m.skin() else { continue };
                    if m.geometry == NONE || m.visible == 0 {
                        continue;
                    }
                    if self.ranges.is_empty() {
                        if scene.geometries()[m.geometry as usize].skin.is_empty() {
                            continue;
                        }
                        self.geometry(scene, draws, b, upload);
                    }
                    let range = &self.ranges[m.geometry as usize];
                    if range.is_empty() {
                        continue;
                    }
                    if self.meshes.is_empty() {
                        self.meshes.extend_from_slice(scene.mesh_refs());
                    }
                    // GPU-only: 0/1 keep their meaning. Larger values point into
                    // the world-space tail of the geometry sphere buffer.
                    let dst = scene.geometries().len() as u32 + jobs.len() as u32;
                    self.meshes[slot].visible = dst + 2;
                    jobs.push([
                        skin.0,
                        range.start,
                        range.end,
                        if b.morph.is_some() { slot as u32 } else { dst },
                    ]);
                }
            }
            upload.replace(&mut b.meshes, self.refs(scene));
            if jobs.is_empty() {
                upload.rebind |= b.skin.take().is_some();
                return;
            }
            let size = (scene.geometries().len() + jobs.len()) as u64 * 16;
            if grow(upload.device, &mut b.geometries, size) {
                upload.rebind = true;
                upload.write(&b.geometries, 0, local);
            }
            let jobs = storage(upload, "skin jobs", &jobs);
            if b.skin
                .as_ref()
                .is_some_and(|s| s.morph != b.morph.is_some())
            {
                b.skin = None;
            }
            if let Some(skin) = &mut b.skin {
                std::mem::replace(&mut skin.jobs, jobs).destroy();
            } else {
                b.skin = Some(Box::new(Gpu::new(upload.device, jobs, b.morph.is_some())));
                upload.rebind = true;
            }
        }
        if let Some(skin) = &mut b.skin {
            skin.rebuild(
                scene,
                &b.worlds,
                &b.geometries,
                self.uploaded.as_ref().unwrap(),
                b.morph.as_ref().map(|m| (&m.state, &b.meshes)),
                upload,
            );
        }
    }

    pub fn refs<'a>(&'a self, scene: &'a Scene) -> &'a [MeshRef] {
        if self.meshes.is_empty() {
            scene.mesh_refs()
        } else {
            &self.meshes
        }
    }

    pub fn bounds(&self, scene: &Scene, geometry: usize, skin: &Skin, reach: f32) -> (Vec3, f32) {
        let range = &self.ranges[geometry];
        let mut lo = Vec3::INFINITY;
        let mut hi = Vec3::NEG_INFINITY;
        for s in &self.spheres[range.start as usize..range.end as usize] {
            let j = s.joint as usize;
            let inv = skin
                .inverse_bind
                .get(j)
                .copied()
                .unwrap_or(Affine3A::IDENTITY);
            let w = skin
                .joints
                .get(j)
                .copied()
                .flatten()
                .filter(|&id| scene.contains(id))
                .map_or(Affine3A::IDENTITY, |id| scene.world(id));
            let p = w.transform_point3(inv.transform_point3(s.center.into()));
            // Satır boyları: taşınan kürenin eksen başına tam uzanımı.
            let axes = (w.matrix3 * inv.matrix3).transpose();
            let r = (s.radius + reach)
                * Vec3::new(
                    axes.x_axis.length(),
                    axes.y_axis.length(),
                    axes.z_axis.length(),
                );
            lo = lo.min(p - r);
            hi = hi.max(p + r);
        }
        ((lo + hi) * 0.5, (hi - lo).length() * 0.5)
    }
}

fn storage<T: Pod>(upload: &mut Upload<'_>, name: &str, data: &[T]) -> Buffer {
    let b = create_buffer(
        upload.device,
        name,
        size_of_val(data).max(size_of::<T>()),
        Usage::STORAGE,
    );
    upload.write(&b, 0, data);
    b
}

struct Compute {
    pipeline: gpu::ComputePipeline,
    bind: Option<gpu::BindGroup>,
    count: u32,
}

impl Compute {
    fn new(device: &gpu::Device, shader: &gpu::ShaderModule, name: &str) -> Self {
        let pipeline = device.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
            label: Some(name),
            layout: None,
            module: shader,
            entry_point: Some(name),
            compilation_options: Default::default(),
            cache: None,
        });
        Self {
            pipeline,
            bind: None,
            count: 0,
        }
    }

    fn bind(&mut self, device: &gpu::Device, count: u32, entries: &[gpu::BindGroupEntry<'_>]) {
        self.count = count;
        self.bind = Some(device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("skin"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries,
        }));
    }

    fn run(&self, pass: &mut gpu::ComputePass<'_>) {
        if self.count == 0 {
            return;
        }
        let (x, y) = dispatch_size(self.count);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, self.bind.as_ref().unwrap(), &[]);
        pass.dispatch_workgroups(x, y, 1);
    }
}

pub struct Gpu {
    pub cull: gpu::ComputePipeline,
    pub layout: gpu::BindGroupLayout,
    pub draw: Option<gpu::BindGroup>,
    palette: Compute,
    bounds: Compute,
    jobs: Buffer,
    morph: bool,
    /// Son kurulan listeler. Tarayıcıda bırakılan tampon çöp toplayıcıyı bekler; her yapı değişiminde birikmesin.
    lists: Vec<Buffer>,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        self.jobs.destroy();
        for buffer in &self.lists {
            buffer.destroy();
        }
    }
}

impl Gpu {
    fn new(device: &gpu::Device, jobs: Buffer, morph: bool) -> Self {
        let source = crate::shaders::pose(morph);
        let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("skin"),
            source: gpu::ShaderSource::Wgsl(source),
        });
        let layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: Some("skin"),
            entries: &[3, 4].map(|binding| gpu::BindGroupLayoutEntry {
                binding,
                visibility: gpu::ShaderStages::VERTEX,
                ty: gpu::BindingType::Buffer {
                    ty: gpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }),
        });
        Self {
            cull: crate::pipeline::cull_pipeline(device, "cull", true, false),
            morph,
            layout,
            draw: None,
            palette: Compute::new(device, &shader, "pose"),
            bounds: Compute::new(device, &shader, "bounds"),
            jobs,
            lists: Vec::new(),
        }
    }

    fn rebuild(
        &mut self,
        scene: &Scene,
        worlds: &Buffer,
        geometries: &Buffer,
        spheres: &Buffer,
        morph: Option<(&Buffer, &Buffer)>,
        upload: &mut Upload<'_>,
    ) {
        let mut ranges = Vec::new();
        let mut joints = Vec::new();
        for skin in scene.skins() {
            ranges.push([joints.len() as u32, skin.joints.len() as u32]);
            for (&node, inv) in skin.joints.iter().zip(&skin.inverse_bind) {
                let slot = node
                    .and_then(|id| scene.slot(id).ok())
                    .map_or(NONE, |slot| slot as u32);
                let [x, y, z, t] = inv.to_cols_array_2d();
                let inverse = World {
                    rows: std::array::from_fn(|i| [x[i], y[i], z[i], t[i]]),
                };
                joints.push(Joint {
                    inverse,
                    slot,
                    padding: [0; 3],
                });
            }
        }
        let count = joints.len() as u32;
        let joints = storage(upload, "joints", &joints);
        let ranges = storage(upload, "skin ranges", &ranges);
        let device = upload.device;
        let palette = create_buffer(
            device,
            "palette",
            count.max(1) as usize * size_of::<World>(),
            Usage::STORAGE,
        );
        for old in self.lists.drain(..) {
            old.destroy();
        }
        self.lists = vec![joints.clone(), ranges.clone(), palette.clone()];
        self.palette.bind(
            device,
            count,
            &[buffer(1, worlds), buffer(3, &joints), buffer(4, &palette)],
        );
        let mut entries = vec![
            buffer(4, &palette),
            buffer(5, &ranges),
            buffer(6, &self.jobs),
            buffer(7, spheres),
            buffer(8, geometries),
        ];
        if let Some((state, meshes)) = morph {
            entries.extend([buffer(2, meshes), buffer(12, state)]);
        }
        self.bounds
            .bind(device, (self.jobs.size() / 16) as u32, &entries);
        self.draw = Some(device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("skin"),
            layout: &self.layout,
            entries: &[buffer(3, &palette), buffer(4, &ranges)],
        }));
    }

    pub fn run(&self, encoder: &mut gpu::CommandEncoder, world: bool) {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        if world {
            self.palette.run(&mut pass);
        }
        self.bounds.run(&mut pass);
    }
}

pub fn vertex_layout() -> gpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [gpu::VertexAttribute; 2] = gpu::vertex_attr_array![7=>Uint16x4,8=>Float32x4];
    gpu::VertexBufferLayout {
        array_stride: size_of::<VertexSkin>() as u64,
        step_mode: gpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgen_core::{Transform, Vertex, glam::Quat};

    /// Döndürülüp eksen boyunca uzatılan kemik: en uzun sütun gerçek uzamadan kısadır.
    #[test]
    fn bounds_contain_sheared_joints() {
        let mut scene = Scene::new();
        let mut joints = Vec::new();
        for x in [-10.0, 10.0] {
            let stretch = scene.add_group(
                None,
                Transform {
                    scale: Vec3::new(4.0, 1.0, 1.0),
                    ..Transform::at(Vec3::new(x, 0.0, 0.0))
                },
            );
            let turn = Transform {
                rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
                ..Default::default()
            };
            joints.push(Some(scene.add_group(Some(stretch), turn)));
        }
        scene.update();
        let d = std::f32::consts::FRAC_1_SQRT_2;
        let points = [[d, d, 0.0], [-d, -d, 0.0], [d, -d, 0.0], [0.0, 0.0, 1.0]];
        let vertices = points.map(|position| Vertex {
            position,
            normal: [0.0; 3],
            uv: [0.0; 2],
        });
        let mut g = Geometry::new([vertices, vertices].concat(), Vec::new());
        g.skin = (0..8)
            .map(|i| VertexSkin {
                joints: [i / 4, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            })
            .collect();
        let mut data = Data::default();
        spheres(&g, &mut data.spheres);
        data.ranges.push(0..data.spheres.len() as u32);
        let skin = Skin {
            inverse_bind: vec![Affine3A::IDENTITY; 2],
            joints,
        };
        let (center, radius) = data.bounds(&scene, 0, &skin, 0.);
        for (v, s) in g.vertices.iter().zip(&g.skin) {
            let world = scene.world(skin.joints[s.joints[0] as usize].unwrap());
            let p = world.transform_point3(v.position.into());
            assert!(
                p.distance(center) <= radius * 1.0001,
                "{p} {center} {radius}"
            );
        }
    }
}
