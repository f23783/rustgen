use crate::buffers::Upload;
use rustgen_core::EnvironmentMap;
use std::collections::HashMap;
use wgpu::{self as gpu, util::DeviceExt};

const FORMAT: gpu::TextureFormat = gpu::TextureFormat::Rgba16Float;
const CUBE: gpu::TextureViewDimension = gpu::TextureViewDimension::Cube;

pub fn lighting_size(width: u32) -> u32 {
    1 << (width / 4).max(256).ilog2()
}

/// three.js uses the height. A 2:1 map has that detail; a tall, narrow one does not,
/// and its cube could take gigabytes.
pub fn sharp_size(width: u32, height: u32) -> u32 {
    height.min((width / 2).max(256))
}

pub fn blur_size(width: u32) -> u32 {
    1 << (width / 8).clamp(256, 512).ilog2()
}

pub fn panorama(upload: &mut Upload, map: &EnvironmentMap) -> gpu::Texture {
    upload.bytes += map.texels.len() as u64 * 8;
    upload.device.create_texture_with_data(
        upload.queue,
        &gpu::TextureDescriptor {
            label: Some("equirectangular"),
            size: gpu::Extent3d {
                width: map.width,
                height: map.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: FORMAT,
            usage: gpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        gpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&map.texels),
    )
}

fn cube(device: &gpu::Device, size: u32, levels: u32) -> gpu::Texture {
    device.create_texture(&gpu::TextureDescriptor {
        label: Some("environment cube"),
        size: gpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: gpu::TextureDimension::D2,
        format: FORMAT,
        usage: gpu::TextureUsages::TEXTURE_BINDING
            | gpu::TextureUsages::RENDER_ATTACHMENT
            | if cfg!(test) {
                gpu::TextureUsages::COPY_SRC
            } else {
                gpu::TextureUsages::empty()
            },
        view_formats: &[],
        texture_binding_view_dimension: Some(CUBE),
    })
}

pub fn view(texture: &gpu::Texture) -> gpu::TextureView {
    texture.create_view(&gpu::TextureViewDescriptor {
        dimension: Some(CUBE),
        ..Default::default()
    })
}

pub struct Filter {
    shader: gpu::ShaderModule,
    passes: HashMap<&'static str, gpu::RenderPipeline>,
    pub sampler: gpu::Sampler,
}

impl Filter {
    pub fn new(device: &gpu::Device) -> Self {
        Self {
            shader: device.create_shader_module(gpu::include_wgsl!("../shaders/filter.wgsl")),
            passes: HashMap::new(),
            sampler: device.create_sampler(&gpu::SamplerDescriptor {
                min_filter: gpu::FilterMode::Linear,
                mag_filter: gpu::FilterMode::Linear,
                mipmap_filter: gpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    pub fn begin<'a>(&'a mut self, device: &'a gpu::Device) -> Bake<'a> {
        Bake {
            filter: self,
            device,
            encoder: device.create_command_encoder(&Default::default()),
        }
    }
}

pub struct Bake<'a> {
    filter: &'a mut Filter,
    device: &'a gpu::Device,
    encoder: gpu::CommandEncoder,
}

impl Bake<'_> {
    pub fn submit(self, queue: &gpu::Queue) {
        queue.submit([self.encoder.finish()]);
    }

    fn render(
        &mut self,
        entry: &'static str,
        input: &gpu::TextureView,
        output: &gpu::Texture,
        mip: u32,
        params: Option<[f32; 4]>,
    ) {
        let device = self.device;
        let shader = &self.filter.shader;
        let pipeline = self.filter.passes.entry(entry).or_insert_with(|| {
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: gpu::VertexState {
                    module: shader,
                    entry_point: None,
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(gpu::FragmentState {
                    module: shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let mut entries = vec![
            gpu::BindGroupEntry {
                binding: 0,
                resource: gpu::BindingResource::Sampler(&self.filter.sampler),
            },
            gpu::BindGroupEntry {
                binding: if input.texture().depth_or_array_layers() == 1 {
                    1
                } else {
                    2
                },
                resource: gpu::BindingResource::TextureView(input),
            },
        ];
        // Immutable per mip, shared only by its six faces.
        let uniform = params.map(|values| {
            device.create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some(entry),
                contents: bytemuck::bytes_of(&values),
                usage: gpu::BufferUsages::UNIFORM,
            })
        });
        if let Some(buffer) = &uniform {
            entries.push(crate::pipeline::buffer(3, buffer));
        }
        let group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some(entry),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        for face in 0..6 {
            let target = output.create_view(&gpu::TextureViewDescriptor {
                dimension: Some(gpu::TextureViewDimension::D2),
                base_array_layer: face,
                array_layer_count: Some(1),
                base_mip_level: mip,
                mip_level_count: Some(1),
                ..Default::default()
            });
            let mut pass = self.encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some(entry),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(gpu::Color::BLACK),
                        store: gpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, face..face + 1);
        }
    }

    pub fn project(&mut self, image: &gpu::Texture, size: u32, sharp: bool) -> gpu::Texture {
        // CubeMapNode always samples the sharp backdrop at level 0.
        let levels = if sharp { 1 } else { size.ilog2() + 1 };
        let result = cube(self.device, size, levels);
        self.render(
            if sharp { "sharp" } else { "project" },
            &image.create_view(&Default::default()),
            &result,
            0,
            None,
        );
        for mip in 1..levels {
            let prev = result.create_view(&gpu::TextureViewDescriptor {
                dimension: Some(CUBE),
                base_mip_level: mip - 1,
                mip_level_count: Some(1),
                ..Default::default()
            });
            self.render("downsample", &prev, &result, mip, None);
        }
        result
    }

    pub fn pmrem(&mut self, source: &gpu::Texture) -> gpu::TextureView {
        let size = source.width();
        let max = size.ilog2() - 3;
        let result = cube(self.device, size, max + 1);
        let input = view(source);
        for mip in 0..=max {
            let r = 1.0 - (1.0 - f64::from(mip) / f64::from(max)).sqrt();
            let (entry, level) = if mip > max - 3 {
                ("integrate", f64::from(size / 16).log2())
            } else {
                let bias = if mip == 0 {
                    0.0
                } else {
                    f64::from(size).log2() + 0.5 * (6.0 / (256.0 * r.powi(4))).log2() + 0.5
                };
                ("ggx", bias)
            };
            self.render(
                entry,
                &input,
                &result,
                mip,
                Some([r as f32, level as f32, 16., 0.]),
            );
        }
        view(&result)
    }

    pub fn blur(&mut self, source: &gpu::Texture, amount: f32) -> gpu::TextureView {
        let t = f64::from(amount) * 9.0 - 1.0;
        let sigma = if t < 0.0 {
            (t + 1.0).max(0.0)
        } else {
            t.exp2()
        } / 64.0;
        let size = 1 << ((6.0 / sigma) as u32).clamp(16, 256).ilog2();
        let detail = (2 * size).min(256);
        let spacing = 2.0 / f64::from(detail);
        let texel = 2.0 / f64::from(size);
        let bake = (sigma * sigma - texel * texel / 3.0 - spacing * spacing / 6.0)
            .max(0.0)
            .sqrt()
            .max(0.25 * texel);
        let radius = if size > 16 {
            (4.0 * bake / spacing).ceil()
        } else {
            0.0
        };
        let level = (source.width() / detail).ilog2();
        let result = cube(self.device, size, 1);
        self.render(
            "gaussian",
            &view(source),
            &result,
            0,
            Some([
                (-0.5 / (bake * bake)) as f32,
                level as f32,
                detail as f32,
                radius as f32,
            ]),
        );
        view(&result)
    }
}

#[cfg(test)]
mod tests;
