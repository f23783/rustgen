use rustgen_render::{Renderer, required_limits};
use wgpu as gpu;

pub struct Target {
    device: gpu::Device,
    queue: gpu::Queue,
    texture: gpu::Texture,
    pub view: gpu::TextureView,
    pub size: (u32, u32),
}

impl Target {
    pub fn new(width: u32, height: u32, format: gpu::TextureFormat) -> (Self, Renderer) {
        let instance = gpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&gpu::RequestAdapterOptions {
            power_preference: gpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .unwrap_or_else(|_| panic!("GPU yok"));
        let info = adapter.get_info();
        eprintln!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
        let (device, queue) = pollster::block_on(adapter.request_device(&gpu::DeviceDescriptor {
            required_limits: required_limits(&adapter),
            ..Default::default()
        }))
        .unwrap();
        let texture = device.create_texture(&gpu::TextureDescriptor {
            label: Some("offscreen"),
            size: gpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format,
            usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let renderer = Renderer::new(device.clone(), queue.clone(), format);
        (
            Self {
                device,
                queue,
                texture,
                view,
                size: (width, height),
            },
            renderer,
        )
    }

    pub fn pixels(&self) -> image::RgbaImage {
        let (width, height) = self.size;
        let row = width * 4;
        let stride = row.next_multiple_of(gpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&gpu::BufferDescriptor {
            label: Some("read pixels"),
            size: u64::from(stride) * u64::from(height),
            usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            gpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: gpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        buffer.map_async(gpu::MapMode::Read, .., |result| result.unwrap());
        self.device
            .poll(gpu::PollType::wait_indefinitely())
            .unwrap();
        let mapped = buffer.get_mapped_range(..).unwrap();
        let mut pixels = Vec::with_capacity((row * height) as usize);
        for line in mapped.as_ref().chunks_exact(stride as usize) {
            pixels.extend_from_slice(&line[..row as usize]);
        }
        image::RgbaImage::from_raw(width, height, pixels).unwrap()
    }
}
