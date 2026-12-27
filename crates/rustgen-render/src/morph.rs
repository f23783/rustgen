use crate::{Upload, buffers::create_buffer, pipeline::buffer};
use rustgen_core::{NONE, NodeId, Scene};
use wgpu::{self as gpu, Buffer, BufferUsages as Usage, util::DrawIndexedIndirectArgs as Draw};

pub struct Gpu {
    pub layout: gpu::BindGroupLayout,
    pub bind: gpu::BindGroup,
    pub cull: gpu::ComputePipeline,
    pub state: Buffer,
    data: Buffer,
    bases: Vec<[u32; 2]>,
    records: Vec<u32>,
    pub dirty: Vec<usize>,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        self.data.destroy();
        self.state.destroy();
    }
}

pub fn sync(
    gpu: &mut Option<Box<Gpu>>,
    scene: &Scene,
    draws: &[Draw],
    geometry: bool,
    structure: bool,
    version: u64,
    upload: &mut Upload<'_>,
) -> bool {
    if structure || geometry {
        let words: usize = scene
            .mesh_refs()
            .iter()
            .filter(|mesh| mesh.visible != 0 && mesh.geometry != NONE)
            .filter_map(|mesh| scene.geometries()[mesh.geometry as usize].morph.as_ref())
            .map(|m| 5 + m.words() + m.targets())
            .sum();
        if words == 0 {
            upload.rebind |= gpu.take().is_some();
            return false;
        }
        let bytes = (scene.len() + words) * 4;
        let gpu = if let Some(gpu) = gpu {
            let old = gpu.state.clone();
            let resized = crate::buffers::grow(upload.device, &mut gpu.state, bytes as u64);
            if resized {
                old.destroy();
            }
            if geometry {
                let (data, bases) = targets(scene, draws, upload);
                std::mem::replace(&mut gpu.data, data).destroy();
                gpu.bases = bases;
            }
            if geometry || resized {
                gpu.bind = bind(upload.device, &gpu.layout, &gpu.data, &gpu.state);
            }
            gpu
        } else {
            let (data, bases) = targets(scene, draws, upload);
            gpu.insert(Box::new(Gpu::new(upload.device, data, bases, bytes)))
        };
        gpu.rebuild(scene, upload);
        upload.rebind = true;
        return true;
    }
    let Some(gpu) = gpu else { return false };
    gpu.dirty.clear();
    if scene.morph_version() != version {
        if scene.morph_version() == version.wrapping_add(1) {
            gpu.update(scene, scene.changed_morphs().iter().copied());
        } else {
            gpu.update(scene, scene.nodes());
        }
        gpu.flush(scene, upload);
    }
    !gpu.dirty.is_empty()
}

fn targets(scene: &Scene, draws: &[Draw], upload: &mut Upload<'_>) -> (Buffer, Vec<[u32; 2]>) {
    let mut bases = Vec::new();
    let mut words = Vec::<u32>::new();
    for (g, d) in scene.geometries().iter().zip(draws) {
        let Some(m) = &g.morph else {
            bases.push([0; 2]);
            continue;
        };
        // vertex_index already includes the draw's base vertex.
        let rows = (words.len() as u32)
            .wrapping_sub((d.base_vertex as u32).wrapping_mul(2 * m.words() as u32));
        words.extend_from_slice(bytemuck::cast_slice(m.rows()));
        bases.push([rows, words.len() as u32]);
        words.extend_from_slice(bytemuck::cast_slice(m.deltas()));
    }
    let device = upload.device;
    let data = create_buffer(
        device,
        "morph targets",
        words.len().max(1) * 4,
        Usage::STORAGE,
    );
    upload.write(&data, 0, &words);
    (data, bases)
}

impl Gpu {
    fn new(device: &gpu::Device, data: Buffer, bases: Vec<[u32; 2]>, bytes: usize) -> Self {
        let layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: Some("morph"),
            entries: &[0, 1].map(|binding| gpu::BindGroupLayoutEntry {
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
        let state = create_buffer(device, "morph state", bytes, Usage::STORAGE);
        let bind = bind(device, &layout, &data, &state);
        Self {
            layout,
            bind,
            data,
            bases,
            state,
            cull: crate::pipeline::cull_pipeline(device, "cull", true, true),
            records: Vec::new(),
            dirty: Vec::new(),
        }
    }

    fn rebuild(&mut self, scene: &Scene, upload: &mut Upload<'_>) {
        let records = &mut self.records;
        records.clear();
        records.resize(scene.len(), 0);
        self.dirty.clear();
        for (slot, mesh) in scene.mesh_refs().iter().enumerate() {
            if mesh.visible == 0 || mesh.geometry == NONE {
                continue;
            }
            let i = mesh.geometry as usize;
            let Some(m) = &scene.geometries()[i].morph else {
                continue;
            };
            records[slot] = records.len() as u32;
            records.extend(self.bases[i]);
            records.extend([m.words() as u32, m.stride() as u32, 0]);
            records.resize(records.len() + m.words() + m.targets(), 0);
        }
        self.update(scene, scene.nodes());
        self.dirty.clear();
        upload.write(&self.state, 0, &self.records);
    }

    pub fn reach(&self, slot: usize) -> f32 {
        let at = self.records[slot] as usize;
        if at == 0 {
            0.
        } else {
            f32::from_bits(self.records[at + 4])
        }
    }

    fn update(&mut self, scene: &Scene, nodes: impl Iterator<Item = NodeId>) {
        for id in nodes {
            let Ok(slot) = scene.slot(id) else { continue };
            let at = self.records[slot] as usize;
            if at == 0 {
                continue;
            }
            let g = &scene.geometries()[scene.mesh_refs()[slot].geometry as usize];
            let m = g.morph.as_ref().unwrap();
            let weights = scene.morph_weights(id);
            self.records[at + 4] = m.reach(weights).to_bits();
            let (active, out) = self.records[at + 5..].split_at_mut(m.words());
            active.fill(0);
            let out = &mut out[..m.targets()];
            out.fill(0);
            for (i, (&w, dst)) in weights.iter().zip(out).enumerate() {
                if w != 0. {
                    active[i / 32] |= 1 << (i % 32);
                    *dst = w.to_bits();
                }
            }
            self.dirty.push(slot);
        }
    }

    fn flush(&mut self, scene: &Scene, upload: &mut Upload<'_>) {
        self.dirty.sort_unstable();
        let ranges = self.dirty.iter().map(|&slot| {
            let at = self.records[slot] as usize;
            let m = scene.geometries()[scene.mesh_refs()[slot].geometry as usize]
                .morph
                .as_ref()
                .unwrap();
            at..at + 5 + m.words() + m.targets()
        });
        upload.ranges(&self.state, &self.records, ranges);
    }
}

fn bind(
    device: &gpu::Device,
    layout: &gpu::BindGroupLayout,
    data: &Buffer,
    state: &Buffer,
) -> gpu::BindGroup {
    device.create_bind_group(&gpu::BindGroupDescriptor {
        label: Some("morph"),
        layout,
        entries: &[buffer(0, data), buffer(1, state)],
    })
}
