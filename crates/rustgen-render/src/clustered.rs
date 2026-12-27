//! Shared cluster geometry and separate main/caster item lists.
use crate::{
    Buffers, Clustering,
    buffers::{Upload, create_buffer, grow},
    cluster::{self, Clusters, Items},
    layout::Layout,
    pipeline::{buffer, cull_pipeline},
};
use rustgen_core::{NONE, Scene};
use std::ops::Range;
use wgpu::{self as gpu, Buffer, BufferUsages as Usage};

#[derive(Default)]
pub struct State {
    cpu: Clusters,
    shared: Option<Shared>,
    pub main: Option<Batch>,
    pub shadow: Option<Batch>,
}

struct Shared {
    vertices: Buffer,
    ext: Option<Buffer>,
    triangles: Buffer,
    indices: Buffer,
    cull: gpu::ComputePipeline,
    layout: gpu::BindGroupLayout,
}

pub struct Batch {
    items: Buffer,
    /// Visible node count of the last culled view.
    pub seen: Buffer,
    pub draws: Draws,
    pub keys: Vec<usize>,
}

#[derive(Clone, PartialEq)]
pub struct Draws {
    pub layout: gpu::BindGroupLayout,
    pub bind: gpu::BindGroup,
    pub indices: Buffer,
    /// One fixed index range per class.
    pub ranges: Vec<Range<u32>>,
}

pub struct Cull {
    pipeline: gpu::ComputePipeline,
    bind: gpu::BindGroup,
    seen: Buffer,
    count: u32,
}

impl Cull {
    pub fn run(&self, encoder: &mut gpu::CommandEncoder) {
        encoder.clear_buffer(&self.seen, 0, None);
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        let (x, y) = crate::dispatch_groups(self.count);
        pass.dispatch_workgroups(x, y, 1);
    }
}

impl Shared {
    fn new(device: &gpu::Device) -> Self {
        let storage = |name, usage| create_buffer(device, name, 4, Usage::STORAGE | usage);
        let entries: [_; 3] = std::array::from_fn(|i| gpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: gpu::ShaderStages::VERTEX,
            ty: gpu::BindingType::Buffer {
                ty: gpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
        Self {
            vertices: storage("cluster vertices", Usage::empty()),
            ext: None,
            triangles: storage("cluster triangles", Usage::empty()),
            indices: storage("cluster indices", Usage::INDEX),
            cull: cull_pipeline(device, "cull_clusters", false, false),
            layout: device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
                label: Some("cluster vertices"),
                entries: &entries,
            }),
        }
    }

    fn draws(&self, device: &gpu::Device, items: &Buffer, ranges: Vec<Range<u32>>) -> Draws {
        let bind = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("cluster vertices"),
            layout: &self.layout,
            entries: &[
                buffer(0, items),
                buffer(1, &self.vertices),
                // Unused by plain shaders. Avoid allocating a dummy extension stream.
                buffer(2, self.ext.as_ref().unwrap_or(&self.vertices)),
            ],
        });
        Draws {
            layout: self.layout.clone(),
            bind,
            indices: self.indices.clone(),
            ranges,
        }
    }

    fn batch(&self, list: Items, upload: &mut Upload<'_>) -> Batch {
        // Exact length: WGSL uses arrayLength to skip excess workgroups in the final row.
        let items = create_buffer(
            upload.device,
            "cluster items",
            size_of_val(list.items.as_slice()),
            Usage::STORAGE,
        );
        upload.write(&items, 0, &list.items);
        let slice = |c: &cluster::ClassSlice| c.first_index..c.first_index + 3 * c.triangles;
        let ranges = list.classes.iter().map(slice).collect();
        Batch {
            draws: self.draws(upload.device, &items, ranges),
            seen: create_buffer(
                upload.device,
                "visible cluster nodes",
                4,
                Usage::STORAGE | Usage::COPY_SRC,
            ),
            items,
            keys: list.classes.iter().map(|c| c.key).collect(),
        }
    }
}

// In browsers a dropped buffer waits for the garbage collector. Regrouping every
// frame would pile them up. Submitted frames keep a destroyed buffer alive.
impl Drop for Batch {
    fn drop(&mut self) {
        self.items.destroy();
        self.seen.destroy();
    }
}

fn append<T: bytemuck::Pod>(
    buffer: &mut Buffer,
    data: &[T],
    from: usize,
    upload: &mut Upload<'_>,
) -> bool {
    let resized = grow(upload.device, buffer, size_of_val(data) as u64);
    let start = if resized { 0 } else { from };
    upload.write(buffer, (start * size_of::<T>()) as u64, &data[start..]);
    resized
}

impl State {
    pub fn clear(&mut self) {
        self.cpu.clear();
        self.main = None;
        self.shadow = None;
    }

    pub fn bind(
        &self,
        device: &gpu::Device,
        b: &Buffers,
        frame: gpu::BindingResource<'_>,
        batch: &Batch,
    ) -> Cull {
        let shared = self.shared.as_ref().unwrap();
        let bind = device.create_bind_group(&gpu::BindGroupDescriptor {
            layout: &shared.cull.get_bind_group_layout(0),
            label: Some("cull clusters"),
            entries: &[
                gpu::BindGroupEntry {
                    binding: 0,
                    resource: frame,
                },
                buffer(1, &b.worlds),
                buffer(2, &b.meshes),
                buffer(3, &b.geometries),
                buffer(8, &batch.items),
                buffer(9, &shared.triangles),
                buffer(10, &batch.seen),
                buffer(11, &shared.indices),
            ],
        });
        Cull {
            pipeline: shared.cull.clone(),
            bind,
            seen: batch.seen.clone(),
            count: (batch.items.size() / size_of::<cluster::Item>() as u64) as u32,
        }
    }

    // On overflow leave the full layout intact. The caller restores the other
    // layout too, so fallback applies to the entire frame.
    pub fn group(
        &mut self,
        scene: &Scene,
        layout: &mut Layout,
        mode: Clustering,
        needs_ext: impl Fn(usize) -> bool,
        upload: &mut Upload<'_>,
    ) -> bool {
        let (current, other) = if layout.caster_materials.is_some() {
            (&mut self.shadow, &mut self.main)
        } else {
            (&mut self.main, &mut self.shadow)
        };
        *current = None;
        let n = layout.draws.len();
        if n == 0
            || mode == Clustering::Never
            || (mode == Clustering::Auto && n < cluster::MIN_GROUPS)
        {
            return true;
        }
        let counts: Vec<_> = layout
            .bases
            .iter()
            .enumerate()
            .map(|(i, &base)| layout.bases.get(i + 1).copied().unwrap_or(layout.instances) - base)
            .collect();
        let mut chosen = if mode == Clustering::Always {
            vec![true; n]
        } else {
            let triangles: Vec<_> = layout.draws.iter().map(|d| d.index_count / 3).collect();
            cluster::select(&counts, &triangles)
        };
        for (pick, key) in chosen.iter_mut().zip(&layout.variants) {
            *pick &= key & crate::layout::DEFORM == 0;
        }
        if !chosen.contains(&true) {
            return true;
        }
        let ids = layout
            .node_batch
            .iter()
            .zip(scene.mesh_refs())
            .filter_map(|(&g, m)| (g != NONE && chosen[g as usize]).then_some(m.geometry));
        let mut added = self.cpu.ensure(scene.geometries(), ids, false);
        let Some(list) = cluster::items(layout, scene.mesh_refs(), &chosen, &self.cpu) else {
            return false;
        };
        if let Some(last) = list.classes.last() {
            // Only drawable classes can request the first extension upload.
            // An all-degenerate selection must not consume its dirty range.
            if self.cpu.ext.is_empty() && list.classes.iter().any(|c| needs_ext(c.key)) {
                added.ext = self.cpu.ensure(scene.geometries(), [], true).ext;
            }
            let bytes = u64::from(last.first_index + 3 * last.triangles) * 4;
            let limits = upload.device.limits();
            let limit = limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size);
            if [
                bytes,
                size_of_val(list.items.as_slice()) as u64,
                size_of_val(self.cpu.vertices.as_slice()) as u64,
                size_of_val(self.cpu.ext.as_slice()) as u64,
                size_of_val(self.cpu.triangles.as_slice()) as u64,
            ]
            .into_iter()
            .any(|size| size > limit)
            {
                return false;
            }
            let shared = self
                .shared
                .get_or_insert_with(|| Shared::new(upload.device));
            let mut changed = grow(upload.device, &mut shared.indices, bytes);
            changed |= append(
                &mut shared.vertices,
                &self.cpu.vertices,
                added.vertices.start,
                upload,
            );
            changed |= append(
                &mut shared.triangles,
                &self.cpu.triangles,
                added.triangles.start,
                upload,
            );
            if !self.cpu.ext.is_empty() {
                let buffer = shared.ext.get_or_insert_with(|| {
                    create_buffer(upload.device, "cluster ext", 4, Usage::STORAGE)
                });
                changed |= append(buffer, &self.cpu.ext, added.ext.start, upload);
            }
            if changed && let Some(batch) = other {
                batch.draws = shared.draws(upload.device, &batch.items, batch.draws.ranges.clone());
            }
            *current = Some(shared.batch(list, upload));
        }
        compact(layout, &counts, &chosen);
        true
    }
}

fn compact(layout: &mut Layout, counts: &[u32], chosen: &[bool]) {
    let mut remap = vec![NONE; chosen.len()];
    let mut next = 0;
    layout.instances = 0;
    for (g, &selected) in chosen.iter().enumerate() {
        if !selected {
            remap[g] = next as u32;
            layout.bases[next] = layout.instances;
            layout.instances += counts[g];
            layout.draws[next] = layout.draws[g];
            layout.variants[next] = layout.variants[g];
            next += 1;
        }
    }
    layout.bases.truncate(next);
    layout.draws.truncate(next);
    layout.variants.truncate(next);
    for g in &mut layout.node_batch {
        if *g != NONE {
            *g = remap[*g as usize];
        }
    }
}
