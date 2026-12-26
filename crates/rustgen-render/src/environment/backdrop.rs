use rustgen_core::{Geometry, Vertex};
use wgpu::{self as gpu, util::DeviceExt};

pub struct Sky {
    vertices: gpu::Buffer,
    indices: gpu::Buffer,
    count: u32,
    shader: gpu::ShaderModule,
    pipelines: Vec<(gpu::TextureFormat, gpu::RenderPipeline)>,
    pub settings: gpu::Buffer,
    recorded: Option<(gpu::TextureFormat, gpu::TextureView, gpu::RenderBundle)>,
}

impl Sky {
    pub fn new(device: &gpu::Device) -> Self {
        let sphere = Geometry::sphere(1., 32, 32);
        let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("background sphere"),
            source: gpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../shaders/frame.wgsl"),
                    include_str!("../shaders/common.wgsl"),
                    include_str!("../shaders/backdrop.wgsl")
                )
                .into(),
            ),
        });
        let buffer = |contents, usage| {
            device.create_buffer_init(&gpu::util::BufferInitDescriptor {
                label: Some("background sphere"),
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(
                bytemuck::cast_slice(&sphere.vertices),
                gpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                bytemuck::cast_slice(&sphere.indices),
                gpu::BufferUsages::INDEX,
            ),
            count: sphere.indices.len() as u32,
            shader,
            pipelines: Vec::with_capacity(2),
            settings: super::settings(device),
            recorded: None,
        }
    }

    pub fn prepare(
        &mut self,
        device: &gpu::Device,
        format: gpu::TextureFormat,
        frame: &gpu::Buffer,
        map: &gpu::TextureView,
        sampler: &gpu::Sampler,
    ) {
        let current = self.recorded.as_ref();
        if current.is_some_and(|(f, view, _)| *f == format && view == map) {
            return;
        }
        let i = self.pipelines.iter().position(|(f, _)| *f == format);
        let i = i.unwrap_or_else(|| {
            let pipeline = create_pipeline(device, &self.shader, format);
            self.pipelines.push((format, pipeline));
            self.pipelines.len() - 1
        });
        let pipeline = &self.pipelines[i].1;
        let group = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("background sphere"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                crate::pipeline::buffer(0, frame),
                crate::pipeline::buffer(3, &self.settings),
                gpu::BindGroupEntry {
                    binding: 4,
                    resource: gpu::BindingResource::TextureView(map),
                },
                gpu::BindGroupEntry {
                    binding: 5,
                    resource: gpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let mut encoder =
            device.create_render_bundle_encoder(&gpu::RenderBundleEncoderDescriptor {
                label: Some("background sphere"),
                color_formats: &[Some(format)],
                depth_stencil: Some(gpu::RenderBundleDepthStencil {
                    format: gpu::TextureFormat::Depth32Float,
                    depth_read_only: false,
                    stencil_read_only: true,
                }),
                sample_count: 1,
                multiview: None,
            });
        encoder.set_pipeline(pipeline);
        encoder.set_bind_group(0, &group, &[]);
        encoder.set_vertex_buffer(0, self.vertices.slice(..));
        encoder.set_index_buffer(self.indices.slice(..), gpu::IndexFormat::Uint32);
        encoder.draw_indexed(0..self.count, 0, 0..1);
        self.recorded = Some((format, map.clone(), encoder.finish(&Default::default())));
    }

    pub fn bundle(&self) -> Option<&gpu::RenderBundle> {
        self.recorded.as_ref().map(|(_, _, bundle)| bundle)
    }
}

fn create_pipeline(
    device: &gpu::Device,
    shader: &gpu::ShaderModule,
    format: gpu::TextureFormat,
) -> gpu::RenderPipeline {
    device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
        label: Some("background sphere"),
        layout: None,
        vertex: gpu::VertexState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &[Some(gpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: gpu::VertexStepMode::Vertex,
                attributes: &gpu::vertex_attr_array![0=>Float32x3,1=>Float32x3],
            })],
        },
        primitive: gpu::PrimitiveState {
            cull_mode: Some(gpu::Face::Front),
            ..Default::default()
        },
        depth_stencil: Some(gpu::DepthStencilState {
            format: gpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(gpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(gpu::FragmentState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}
