use bytemuck::{Pod, Zeroable};
use rustgen_core::{Light, MeshRef, Vertex, World};
use wgpu::{
    Buffer, BufferDescriptor, BufferUsages as Usage, Device, Queue,
    util::DrawIndexedIndirectArgs as Draw,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Frame {
    pub view: [[f32; 4]; 4],
    pub projection: [[f32; 4]; 4],
    pub planes: [[f32; 4]; 6],
    pub nodes: u32,
    pub light_count: u32,
    pub encode_srgb: u32,
    pub material_count: u32,
    pub direct: u32,
    pub tone_mapping: u32,
    pub exposure: f32,
    pub padding: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuLight {
    color: [f32; 3],
    kind: u32,
    vector: [f32; 3],
    cutoff: f32,
    decay: f32,
    padding: [f32; 3],
}

impl From<&Light> for GpuLight {
    fn from(light: &Light) -> Self {
        match *light {
            Light::Ambient { color, intensity } => Self {
                color: (color * intensity).to_array(),
                ..Self::zeroed()
            },
            Light::Directional {
                color,
                intensity,
                direction,
                ..
            } => Self {
                color: (color * intensity).to_array(),
                kind: 1,
                vector: direction.to_array(),
                ..Self::zeroed()
            },
            Light::Point {
                color,
                intensity,
                position,
                distance,
                decay,
                ..
            } => Self {
                color: (color * intensity).to_array(),
                kind: 2,
                vector: position.to_array(),
                cutoff: distance,
                decay,
                padding: [0.; 3],
            },
        }
    }
}

pub struct Buffers {
    pub frame: Buffer,
    pub worlds: Buffer,
    pub meshes: Buffer,
    pub materials: Buffer,
    pub lights: Buffer,
    pub geometries: Buffer,
    pub batches: Batches,
    pub vertices: Buffer,
    pub ext: Option<Buffer>,
    pub weights: Option<Buffer>,
    pub morph: Option<Box<crate::morph::Gpu>>,
    pub skin: Option<Box<crate::skin::Gpu>>,
    pub sorted: Option<Buffer>,
    pub indices: Buffer,
}

impl Buffers {
    pub fn skin_draw(&self) -> (wgpu::BindGroup, Buffer) {
        (
            self.skin.as_ref().unwrap().draw.clone().unwrap(),
            self.weights.clone().unwrap(),
        )
    }
    pub fn new(device: &Device) -> Self {
        let create = |name, size, usage| create_buffer(device, name, size, usage);
        let storage = Usage::STORAGE;
        Self {
            frame: create("frame", size_of::<Frame>(), Usage::UNIFORM),
            worlds: create("worlds", size_of::<World>(), storage),
            meshes: create("meshes", size_of::<MeshRef>(), storage),
            materials: create("materials", 32, storage),
            lights: create("lights", size_of::<GpuLight>(), storage),
            geometries: create("geometries", 16, storage),
            batches: Batches::new(device),
            ext: None,
            weights: None,
            morph: None,
            skin: None,
            sorted: None,
            vertices: create("vertices", size_of::<Vertex>(), Usage::VERTEX),
            indices: create("indices", 4, Usage::INDEX),
        }
    }
}

// Called only for buffers that will be fully rewritten.
pub fn grow(device: &Device, buffer: &mut Buffer, bytes: u64) -> bool {
    let old = buffer.size();
    if bytes <= old {
        return false;
    }
    let limits = device.limits();
    let mut limit = limits.max_buffer_size;
    if buffer.usage().contains(Usage::STORAGE) {
        limit = limit.min(limits.max_storage_buffer_binding_size);
    }
    let size = bytes.max((old + old / 2).next_multiple_of(4).min(limit & !3));
    assert!(
        size <= limit,
        "buffer size {bytes} exceeds device limit {limit}"
    );
    *buffer = device.create_buffer(&BufferDescriptor {
        label: None,
        size,
        usage: buffer.usage(),
        mapped_at_creation: false,
    });
    true
}

pub struct Upload<'a> {
    pub device: &'a Device,
    pub queue: &'a Queue,
    pub bytes: u64,
    pub rebind: bool,
}

impl Upload<'_> {
    pub fn replace<T: Pod>(&mut self, buffer: &mut Buffer, values: &[T]) {
        self.rebind |= self.fill(buffer, values);
    }

    fn fill<T: Pod>(&mut self, buffer: &mut Buffer, values: &[T]) -> bool {
        let grew = grow(self.device, buffer, size_of_val(values) as u64);
        self.write(buffer, 0, values);
        grew && buffer.usage().contains(Usage::STORAGE)
    }

    // Sorted word ranges. Bridge gaps of at most one cache line.
    pub fn ranges(
        &mut self,
        buffer: &Buffer,
        data: &[u32],
        mut ranges: impl Iterator<Item = std::ops::Range<usize>>,
    ) {
        let Some(mut run) = ranges.next() else {
            return;
        };
        for r in ranges {
            if r.start > run.end + 16 {
                self.write(buffer, run.start as u64 * 4, &data[run]);
                run = r;
            } else {
                run.end = run.end.max(r.end);
            }
        }
        self.write(buffer, run.start as u64 * 4, &data[run]);
    }

    pub fn write<T: Pod>(&mut self, buffer: &Buffer, offset: u64, values: &[T]) {
        if !values.is_empty() {
            let bytes = bytemuck::cast_slice(values);
            self.queue.write_buffer(buffer, offset, bytes);
            self.bytes += bytes.len() as u64;
        }
    }
}

pub fn vertex_buffer<'a>(device: &Device, slot: &'a mut Option<Buffer>, bytes: u64) -> &'a Buffer {
    let b = slot.get_or_insert_with(|| {
        device.create_buffer(&BufferDescriptor {
            label: None,
            size: bytes.max(4),
            usage: Usage::VERTEX | Usage::COPY_DST,
            mapped_at_creation: false,
        })
    });
    grow(device, b, bytes);
    b
}

pub struct Batches {
    pub node_batch: Buffer,
    pub batch_base: Buffer,
    pub indirect: Buffer,
    pub reset: Buffer,
    pub visible: Buffer,
}

pub fn create_buffer(device: &Device, name: &str, size: usize, usage: Usage) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some(name),
        size: size as u64,
        usage: usage | Usage::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Batches {
    pub fn new(device: &Device) -> Self {
        let create = |name, size, usage| create_buffer(device, name, size, usage);
        let storage = Usage::STORAGE;
        Self {
            node_batch: create("node_batch", 4, storage),
            batch_base: create("batch_base", 4, storage),
            indirect: create(
                "indirect",
                size_of::<Draw>(),
                storage | Usage::INDIRECT | Usage::COPY_SRC,
            ),
            reset: create("reset", size_of::<Draw>(), Usage::COPY_SRC),
            visible: create("visible", 4, storage | Usage::VERTEX),
        }
    }

    pub fn update(
        &mut self,
        layout: &crate::layout::Layout,
        views: u32,
        upload: &mut Upload<'_>,
    ) -> bool {
        let mut rebind = upload.fill(&mut self.node_batch, &layout.node_batch);
        rebind |= upload.fill(&mut self.batch_base, &layout.bases);
        upload.fill(&mut self.reset, &layout.draws);
        rebind |= self.reserve(upload.device, layout, views);
        rebind
    }

    pub fn reserve(&mut self, device: &Device, layout: &crate::layout::Layout, views: u32) -> bool {
        let indirect = grow(
            device,
            &mut self.indirect,
            u64::from(views) * layout.draws.len() as u64 * crate::DRAW_SIZE,
        );
        grow(
            device,
            &mut self.visible,
            u64::from(views) * u64::from(layout.instances) * 4,
        ) || indirect
    }
}
