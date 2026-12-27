use crate::{
    buffers::{Batches, Buffers},
    layout::Variant,
    shadow::Sampling,
    textures,
};
use rustgen_core::{Vertex, VertexExt};
use std::collections::HashMap;
use wgpu::{self as gpu, ShaderStages as Stage, util::DeviceExt};

pub struct Pipelines {
    cull: gpu::ComputePipeline,
    pub maps: gpu::BindGroupLayout,
    variants: [Option<DrawPipelines>; 8],
    active: usize,
    dfg: gpu::TextureView,
    sampler: gpu::Sampler,
}

pub struct DrawPipelines {
    pub draw: HashMap<(Variant, bool, gpu::TextureFormat, bool), gpu::RenderPipeline>,
    pub maps: gpu::BindGroupLayout,
    shader: gpu::ShaderModule,
    draw_layout: gpu::BindGroupLayout,
    skin: Option<gpu::BindGroupLayout>,
    morph: Option<(gpu::ShaderModule, gpu::BindGroupLayout)>,
}

pub struct Bindings {
    pub cull: gpu::BindGroup,
    pub draw: gpu::BindGroup,
}

fn draw_layout(device: &gpu::Device, shadows: bool, environment: bool) -> gpu::BindGroupLayout {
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
    let depth = |dimension| gpu::BindingType::Texture {
        sample_type: gpu::TextureSampleType::Depth,
        view_dimension: dimension,
        multisampled: false,
    };
    let entries = [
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
        entry(7, Stage::FRAGMENT, storage),
        entry(
            8,
            Stage::FRAGMENT,
            depth(gpu::TextureViewDimension::D2Array),
        ),
        entry(
            9,
            Stage::FRAGMENT,
            depth(gpu::TextureViewDimension::CubeArray),
        ),
        entry(
            10,
            Stage::FRAGMENT,
            gpu::BindingType::Sampler(gpu::SamplerBindingType::Comparison),
        ),
    ];
    let mut entries = entries[..if shadows { 11 } else { 7 }].to_vec();
    if environment {
        entries.extend([
            entry(11, Stage::FRAGMENT, buffer(gpu::BufferBindingType::Uniform)),
            entry(
                12,
                Stage::FRAGMENT,
                gpu::BindingType::Texture {
                    sample_type: gpu::TextureSampleType::Float { filterable: true },
                    view_dimension: gpu::TextureViewDimension::Cube,
                    multisampled: false,
                },
            ),
            entry(
                13,
                Stage::FRAGMENT,
                gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
            ),
        ]);
    }
    device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
        label: Some("draw"),
        entries: &entries,
    })
}

pub fn cull_pipeline(
    device: &gpu::Device,
    entry: &str,
    skin: bool,
    morph: bool,
) -> gpu::ComputePipeline {
    let source = crate::shaders::cull(skin, morph);
    let cull_shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
        label: Some("cull"),
        source: gpu::ShaderSource::Wgsl(source),
    });
    device.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: &cull_shader,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

impl Pipelines {
    pub fn new(device: &gpu::Device, queue: &gpu::Queue) -> Self {
        let maps = textures::layout(device);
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
            cull: cull_pipeline(device, "cull", false, false),
            variants: std::array::from_fn(|i| {
                (i == 0).then(|| DrawPipelines::new(device, &maps, false, false, None))
            }),
            active: 0,
            maps,
            dfg,
            sampler,
        }
    }

    pub fn cull<'a>(&'a self, b: &'a Buffers) -> &'a gpu::ComputePipeline {
        if let Some(m) = &b.morph {
            return &m.cull;
        }
        b.skin.as_ref().map_or(&self.cull, |s| &s.cull)
    }

    pub fn select(&mut self, device: &gpu::Device, shadows: bool, environment: bool, b: &Buffers) {
        self.active = usize::from(shadows)
            | (usize::from(environment) << 1)
            | (usize::from(b.skin.is_some()) << 2);
        let active = self.variants[self.active].get_or_insert_with(|| {
            DrawPipelines::new(device, &self.maps, shadows, environment, b.skin.as_deref())
        });
        if let Some(m) = &b.morph {
            active.morph.get_or_insert_with(|| {
                let source = crate::shaders::draw(shadows, environment, b.skin.is_some(), true);
                let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
                    label: Some("morph draw"),
                    source: gpu::ShaderSource::Wgsl(source),
                });
                (shader, m.layout.clone())
            });
        }
    }

    pub fn current(&self) -> &DrawPipelines {
        self.variants[self.active].as_ref().unwrap()
    }
    pub fn current_mut(&mut self) -> &mut DrawPipelines {
        self.variants[self.active].as_mut().unwrap()
    }

    pub fn bind(
        &self,
        device: &gpu::Device,
        b: &Buffers,
        sampling: Option<&Sampling>,
        environment: Option<&crate::environment::Lighting>,
    ) -> Bindings {
        let cull = bind_cull(
            device,
            self.cull(b),
            b,
            &b.batches,
            b.frame.as_entire_binding(),
        );
        let mut entries = vec![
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
        ];
        if let Some(s) = sampling {
            entries.extend(s.entries());
        }
        if let Some(e) = environment {
            entries.extend(e.entries());
        }
        let pipelines = self.current();
        let draw = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("draw"),
            layout: &pipelines.draw_layout,
            entries: &entries,
        });
        Bindings { cull, draw }
    }
}

pub fn buffer(binding: u32, b: &gpu::Buffer) -> gpu::BindGroupEntry<'_> {
    gpu::BindGroupEntry {
        binding,
        resource: b.as_entire_binding(),
    }
}

pub fn bind_cull(
    device: &gpu::Device,
    pipeline: &gpu::ComputePipeline,
    b: &Buffers,
    batches: &Batches,
    frame: gpu::BindingResource<'_>,
) -> gpu::BindGroup {
    let mut entries = vec![
        gpu::BindGroupEntry {
            binding: 0,
            resource: frame,
        },
        buffer(1, &b.worlds),
        buffer(2, &b.meshes),
        buffer(3, &b.geometries),
        buffer(4, &batches.node_batch),
        buffer(5, &batches.batch_base),
        buffer(6, &batches.indirect),
        buffer(7, &batches.visible),
    ];
    if let Some(m) = &b.morph {
        entries.push(buffer(12, &m.state));
    }
    device.create_bind_group(&gpu::BindGroupDescriptor {
        label: Some("cull"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    })
}

impl DrawPipelines {
    pub fn new(
        device: &gpu::Device,
        maps: &gpu::BindGroupLayout,
        shadows: bool,
        environment: bool,
        skin: Option<&crate::skin::Gpu>,
    ) -> Self {
        let source = crate::shaders::draw(shadows, environment, skin.is_some(), false);
        let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("draw"),
            source: gpu::ShaderSource::Wgsl(source),
        });
        Self {
            draw: HashMap::new(),
            maps: maps.clone(),
            shader,
            morph: None,
            skin: skin.map(|s| s.layout.clone()),
            draw_layout: draw_layout(device, shadows, environment),
        }
    }

    pub fn ensure(
        &mut self,
        device: &gpu::Device,
        v: Variant,
        back: bool,
        format: gpu::TextureFormat,
        clusters: Option<&gpu::BindGroupLayout>,
    ) -> &gpu::RenderPipeline {
        let key = (v, back, format, clusters.is_some());
        self.draw.entry(key).or_insert_with(|| {
            let mapped = v.maps.contains(&true);
            let (shader, morph) = if v.morph {
                let (shader, layout) = self.morph.as_ref().unwrap();
                (shader, Some(layout))
            } else {
                (&self.shader, None)
            };
            let layouts = [
                Some(&self.draw_layout),
                mapped.then_some(&self.maps),
                if v.skin { self.skin.as_ref() } else { clusters },
                morph,
            ];
            let layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
                label: Some("draw"),
                bind_group_layouts: &layouts[..if v.morph {
                    4
                } else if clusters.is_some() || v.skin {
                    3
                } else {
                    1 + usize::from(mapped)
                }],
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
            let vertex = if v.skin {
                if v.ext {
                    "skinned_ext"
                } else if mapped {
                    "skinned_uv"
                } else {
                    "skinned"
                }
            } else if clusters.is_some() {
                if v.ext {
                    "clustered_ext"
                } else if mapped {
                    "clustered_uv"
                } else {
                    "clustered"
                }
            } else if v.ext {
                "instanced_ext"
            } else if mapped {
                "vertex_uv"
            } else {
                "vertex"
            };
            let name;
            let vertex = if v.morph {
                name = format!("morph_{vertex}");
                &name
            } else {
                vertex
            };
            let attributes = gpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 3=>Float32x2];
            let mut buffers = [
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
                None,
            ];
            let mut count = 2 + usize::from(v.ext);
            if v.skin {
                buffers[count] = Some(crate::skin::vertex_layout());
                count += 1;
            }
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
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(&layout),
                vertex: gpu::VertexState {
                    module: shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: if clusters.is_some() {
                        &[]
                    } else {
                        &buffers[..count]
                    },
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
                    module: shader,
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
            })
        })
    }
}
