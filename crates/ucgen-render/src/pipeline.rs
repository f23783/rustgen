use crate::{buffers::Buffers, layout::VARIANTS};
use ucgen_core::Vertex;
use wgpu::{self as gpu, ShaderStages as Stage, util::DeviceExt};

pub struct Pipelines {
    pub cull: gpu::ComputePipeline,
    pub draw: [gpu::RenderPipeline; VARIANTS],
    draw_layout: gpu::BindGroupLayout,
    dfg: gpu::TextureView,
    sampler: gpu::Sampler,
}

pub struct Bindings {
    pub cull: gpu::BindGroup,
    pub draw: gpu::BindGroup,
}

fn draw_layout(device: &gpu::Device) -> gpu::BindGroupLayout {
    let entry = |binding, visibility, ty| gpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    let buffer = |ty| gpu::BindingType::Buffer {
        ty,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let storage = buffer(gpu::BufferBindingType::Storage { read_only: true });
    device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
        label: Some("draw"),
        entries: &[
            entry(
                0,
                Stage::VERTEX_FRAGMENT,
                buffer(gpu::BufferBindingType::Uniform),
            ),
            entry(1, Stage::VERTEX, storage),
            entry(2, Stage::VERTEX, storage),
            entry(3, Stage::FRAGMENT, storage),
            entry(4, Stage::FRAGMENT, storage),
            entry(
                5,
                Stage::FRAGMENT,
                gpu::BindingType::Texture {
                    sample_type: gpu::TextureSampleType::Float { filterable: true },
                    view_dimension: gpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                6,
                Stage::FRAGMENT,
                gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

impl Pipelines {
    pub fn new(device: &gpu::Device, queue: &gpu::Queue, format: gpu::TextureFormat) -> Self {
        let cull_shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("cull"),
            source: gpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("shaders/common.wgsl"),
                    include_str!("shaders/cull.wgsl")
                )
                .into(),
            ),
        });
        let cull = device.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
            label: Some("cull"),
            layout: None,
            module: &cull_shader,
            entry_point: Some("cull"),
            compilation_options: Default::default(),
            cache: None,
        });
        let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("draw"),
            source: gpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("shaders/common.wgsl"),
                    include_str!("shaders/draw.wgsl")
                )
                .into(),
            ),
        });
        let draw_layout = draw_layout(device);
        let layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
            label: Some("draw"),
            bind_group_layouts: &[Some(&draw_layout)],
            immediate_size: 0,
        });
        let draw = std::array::from_fn(|variant| {
            let fragment = if variant < 2 { "basic" } else { "standard" };
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&layout),
                vertex: gpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[
                        Some(gpu::VertexBufferLayout {
                            array_stride: size_of::<Vertex>() as u64,
                            step_mode: gpu::VertexStepMode::Vertex,
                            attributes: &gpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                        }),
                        Some(gpu::VertexBufferLayout {
                            array_stride: 4,
                            step_mode: gpu::VertexStepMode::Instance,
                            attributes: &gpu::vertex_attr_array![2 => Uint32],
                        }),
                    ],
                },
                primitive: gpu::PrimitiveState {
                    front_face: gpu::FrontFace::Ccw,
                    cull_mode: (variant % 2 == 0).then_some(gpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(gpu::DepthStencilState {
                    format: gpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(gpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(gpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        // Exact RG16F texels from three.js r188 nodes/functions/BSDF/DFGLUT.js.
        let dfg = device
            .create_texture_with_data(
                queue,
                &gpu::TextureDescriptor {
                    label: Some("DFG"),
                    size: gpu::Extent3d {
                        width: 16,
                        height: 16,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: gpu::TextureDimension::D2,
                    format: gpu::TextureFormat::Rg16Float,
                    usage: gpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
                gpu::util::TextureDataOrder::LayerMajor,
                include_bytes!("shaders/dfg.rg16f"),
            )
            .create_view(&Default::default());
        let sampler = device.create_sampler(&gpu::SamplerDescriptor {
            min_filter: gpu::FilterMode::Linear,
            mag_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            cull,
            draw,
            draw_layout,
            dfg,
            sampler,
        }
    }

    pub fn bind(&self, device: &gpu::Device, b: &Buffers) -> Bindings {
        fn buffer(binding: u32, b: &gpu::Buffer) -> gpu::BindGroupEntry<'_> {
            gpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            }
        }
        let cull = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("cull"),
            layout: &self.cull.get_bind_group_layout(0),
            entries: &[
                buffer(0, &b.frame),
                buffer(1, &b.worlds),
                buffer(2, &b.meshes),
                buffer(3, &b.geometries),
                buffer(4, &b.node_batch),
                buffer(5, &b.batch_base),
                buffer(6, &b.indirect),
                buffer(7, &b.visible),
            ],
        });
        let draw = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("draw"),
            layout: &self.draw_layout,
            entries: &[
                buffer(0, &b.frame),
                buffer(1, &b.worlds),
                buffer(2, &b.meshes),
                buffer(3, &b.materials),
                buffer(4, &b.lights),
                gpu::BindGroupEntry {
                    binding: 5,
                    resource: gpu::BindingResource::TextureView(&self.dfg),
                },
                gpu::BindGroupEntry {
                    binding: 6,
                    resource: gpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Bindings { cull, draw }
    }
}
