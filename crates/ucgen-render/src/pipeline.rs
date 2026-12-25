use crate::{buffers::Buffers, layout::Variant, textures};
use std::collections::HashMap;
use ucgen_core::{Vertex, VertexExt};
use wgpu::{self as gpu, ShaderStages as Stage, util::DeviceExt};

pub struct Pipelines {
    pub cull: gpu::ComputePipeline,
    pub draw: HashMap<(Variant, bool, gpu::TextureFormat), gpu::RenderPipeline>,
    pub maps: gpu::BindGroupLayout,
    shader: gpu::ShaderModule,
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
    pub fn new(device: &gpu::Device, queue: &gpu::Queue) -> Self {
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
            draw: HashMap::new(),
            maps: textures::layout(device),
            shader,
            draw_layout,
            dfg,
            sampler,
        }
    }

    pub fn ensure(
        &mut self,
        device: &gpu::Device,
        v: Variant,
        back: bool,
        format: gpu::TextureFormat,
    ) {
        let key = (v, back, format);
        if self.draw.contains_key(&key) {
            return;
        }
        let mapped = v.maps.contains(&true);
        let layouts = [Some(&self.draw_layout), Some(&self.maps)];
        let layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
            label: Some("draw"),
            bind_group_layouts: &layouts[..1 + usize::from(mapped)],
            immediate_size: 0,
        });
        let fragment = match (v.standard, mapped, v.ext) {
            (false, false, false) => "basic",
            (false, false, true) => "basic_colored",
            (false, true, _) => "basic_mapped",
            (true, false, false) => "standard",
            (true, false, true) => "standard_colored",
            (true, true, _) => "standard_mapped",
        };
        let vertex = if v.ext {
            "vertex_ext"
        } else if mapped {
            "vertex_uv"
        } else {
            "vertex"
        };
        let attributes = gpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 3=>Float32x2];
        let buffers = [
            Some(gpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: gpu::VertexStepMode::Vertex,
                attributes: &attributes[..2 + usize::from(mapped || v.ext)],
            }),
            Some(gpu::VertexBufferLayout {
                array_stride: 4,
                step_mode: gpu::VertexStepMode::Instance,
                attributes: &gpu::vertex_attr_array![2 => Uint32],
            }),
            Some(gpu::VertexBufferLayout {
                array_stride: size_of::<VertexExt>() as u64,
                step_mode: gpu::VertexStepMode::Vertex,
                attributes: &gpu::vertex_attr_array![4=>Float32x4,5=>Float32x4,6=>Float32x2],
            }),
        ];
        let flags = [
            ("colors", v.colors),
            ("flat_shading", v.flat),
            ("mask", v.mask),
            ("blend", v.blend),
            ("has_color", v.maps[0]),
            ("has_mr", v.maps[1]),
            ("has_normal", v.maps[2]),
            ("has_ao", v.maps[3]),
            ("has_emission", v.maps[4]),
        ];
        let constants = flags.map(|(name, value)| (name, f64::from(value)));
        let pipeline = device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
            label: Some(fragment),
            layout: Some(&layout),
            vertex: gpu::VertexState {
                module: &self.shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: &buffers[..2 + usize::from(v.ext)],
            },
            primitive: gpu::PrimitiveState {
                cull_mode: if back {
                    Some(gpu::Face::Front)
                } else if v.double && !v.blend {
                    None
                } else {
                    Some(gpu::Face::Back)
                },
                ..Default::default()
            },
            depth_stencil: Some(gpu::DepthStencilState {
                format: gpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(!v.blend),
                depth_compare: Some(if v.blend {
                    gpu::CompareFunction::LessEqual
                } else {
                    gpu::CompareFunction::Less
                }),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(gpu::FragmentState {
                module: &self.shader,
                entry_point: Some(fragment),
                compilation_options: gpu::PipelineCompilationOptions {
                    constants: &constants,
                    ..Default::default()
                },
                targets: &[Some(gpu::ColorTargetState {
                    format,
                    blend: v.blend.then_some(gpu::BlendState::ALPHA_BLENDING),
                    write_mask: gpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.draw.insert(key, pipeline);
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
