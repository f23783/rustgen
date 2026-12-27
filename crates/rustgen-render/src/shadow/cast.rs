use crate::{
    SceneCache,
    bundle::{Command, Commands},
    layout::{BLEND, Layout},
};
use rustgen_core::{Alpha, Map, Material, Scene, Side, Vertex, VertexExt};
use std::collections::HashMap;
use wgpu as gpu;

// Only state used by the depth pass enters the dirty check.
#[derive(Clone, Copy, PartialEq)]
struct Caster {
    double: bool,
    mask: Option<(f32, Option<Map>)>,
}

impl From<&Material> for Caster {
    fn from(m: &Material) -> Self {
        Self {
            double: m.side == Side::Double,
            mask: match m.alpha {
                Alpha::Mask(t) if t > 0. => Some((t, m.color_map)),
                _ => None,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Variant {
    skin: bool,
    morph: bool,
    double: bool,
    uv: Option<u32>,
}

type Class = (Variant, Option<usize>);

impl Caster {
    fn class(
        self,
        cache: &mut SceneCache,
        device: &gpu::Device,
        maps: &gpu::BindGroupLayout,
    ) -> Option<Class> {
        // No color map means alpha = 1. The override discards equality.
        if matches!(self.mask, Some((t, None)) if t >= 1.) {
            return None;
        }
        let map = self.mask.and_then(|(_, map)| map);
        let set = cache
            .textures
            .set(device, maps, [map, None, None, None, None]);
        let variant = Variant {
            skin: false,
            morph: false,
            double: self.double,
            uv: map.map(|m| m.uv_set),
        };
        Some((variant, set))
    }
}

pub struct Casters {
    materials: Vec<Caster>,
    classes: Vec<Class>,
    pub layout: Layout,
}

impl Casters {
    pub fn new() -> Self {
        Self {
            materials: Vec::new(),
            classes: Vec::new(),
            layout: Layout::shadows(),
        }
    }

    // A cutoff, layer or UV transform change invalidates depth, but leaves
    // instance grouping intact when the page, sampler and UV stream match.
    pub fn update_materials(
        &mut self,
        scene: &Scene,
        cache: &mut SceneCache,
        device: &gpu::Device,
        maps: &gpu::BindGroupLayout,
        textures_changed: bool,
    ) -> (bool, bool) {
        let mut dirty = false;
        for ((&used, old), m) in self
            .layout
            .caster_materials
            .as_ref()
            .unwrap()
            .iter()
            .zip(&mut self.materials)
            .zip(scene.materials())
        {
            if !used {
                continue;
            }
            let new = Caster::from(m);
            if textures_changed && let Some((_, Some(map))) = new.mask {
                dirty |= cache.textures.changed(map);
            }
            if *old != new {
                if old.class(cache, device, maps) != new.class(cache, device, maps) {
                    return (true, true);
                }
                dirty = true;
                *old = new;
            }
        }
        (dirty, false)
    }

    pub fn cluster(
        &mut self,
        scene: &Scene,
        cache: &mut SceneCache,
        upload: &mut crate::Upload<'_>,
    ) -> bool {
        cache.clusters.group(
            scene,
            &mut self.layout,
            cache.clustering,
            |key| self.classes[key].0.uv == Some(1),
            upload,
        )
    }

    pub fn group(
        &mut self,
        scene: &Scene,
        cache: &mut SceneCache,
        device: &gpu::Device,
        maps: &gpu::BindGroupLayout,
    ) {
        let mut keys = Vec::with_capacity(scene.materials().len());
        let mut ids = HashMap::new();
        self.classes.clear();
        self.materials.clear();
        for m in scene.materials() {
            let c = Caster::from(m);
            self.materials.push(c);
            let Some(class) = c.class(cache, device, maps) else {
                keys.push(BLEND); // excluded from the indirect layout
                continue;
            };
            keys.push(*ids.entry(class).or_insert_with(|| {
                self.classes.push(class);
                self.classes.len() - 1
            }));
        }
        self.layout.group(
            cache.skin.refs(scene),
            &keys,
            &cache.geometry_draws,
            false,
            scene.geometries(),
        );
    }
}

pub struct CastPipelines {
    pub layout: gpu::BindGroupLayout,
    module: gpu::ShaderModule,
    skin: Option<gpu::BindGroupLayout>,
    pipelines: HashMap<(Variant, bool), gpu::RenderPipeline>,
}

impl CastPipelines {
    pub fn new(device: &gpu::Device, b: &crate::Buffers) -> Self {
        use gpu::ShaderStages as Stage;
        let entries = [
            Stage::VERTEX_FRAGMENT,
            Stage::VERTEX,
            Stage::VERTEX,
            Stage::FRAGMENT,
        ];
        let entries: [_; 4] = std::array::from_fn(|i| gpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: entries[i],
            count: None,
            ty: gpu::BindingType::Buffer {
                ty: if i == 0 {
                    gpu::BufferBindingType::Uniform
                } else {
                    gpu::BufferBindingType::Storage { read_only: true }
                },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        });
        let layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: Some("shadow draw"),
            entries: &entries,
        });
        let source = crate::shaders::cast(b.skin.is_some(), b.morph.is_some());
        let module = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some("cast"),
            source: gpu::ShaderSource::Wgsl(source),
        });
        Self {
            layout,
            module,
            skin: b.skin.as_ref().map(|s| s.layout.clone()),
            pipelines: HashMap::new(),
        }
    }

    pub fn commands(
        &mut self,
        device: &gpu::Device,
        maps: &gpu::BindGroupLayout,
        casters: &Casters,
        cache: &SceneCache,
        b: &crate::Buffers,
    ) -> Commands {
        Commands::new(
            b,
            &casters.layout,
            cache.clusters.shadow.as_ref(),
            |key, base, clusters| {
                let (mut variant, set) = casters.classes[key & !crate::layout::DEFORM];
                variant.morph = key & crate::layout::MORPH != 0;
                variant.skin = key & crate::layout::SKIN != 0;
                let pipeline = self
                    .pipelines
                    .entry((variant, clusters.is_some()))
                    .or_insert_with(|| {
                        create_pipeline(
                            device,
                            &self.module,
                            &self.layout,
                            maps,
                            variant,
                            b.morph
                                .as_ref()
                                .filter(|_| variant.morph)
                                .map(|m| &m.layout),
                            if variant.skin {
                                self.skin.as_ref()
                            } else {
                                clusters
                            },
                        )
                    });
                Command {
                    pipeline: pipeline.clone(),
                    maps: set.map(|id| cache.textures.groups[id].clone()),
                    base,
                    skin: variant.skin,
                    morph: variant.morph,
                    ext: clusters.is_none() && variant.uv == Some(1),
                }
            },
        )
    }
}

fn create_pipeline(
    device: &gpu::Device,
    module: &gpu::ShaderModule,
    layout: &gpu::BindGroupLayout,
    maps: &gpu::BindGroupLayout,
    v: Variant,
    morph: Option<&gpu::BindGroupLayout>,
    extra: Option<&gpu::BindGroupLayout>,
) -> gpu::RenderPipeline {
    let masked = v.uv.is_some();
    let layouts = [Some(layout), masked.then_some(maps), extra, morph];
    let layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
        label: Some("cast"),
        bind_group_layouts: &layouts[..if v.morph {
            4
        } else if extra.is_some() {
            3
        } else {
            1 + usize::from(masked)
        }],
        immediate_size: 0,
    });
    let attributes = [
        gpu::VertexAttribute {
            format: gpu::VertexFormat::Float32x3,
            offset: 0,
            shader_location: 0,
        },
        gpu::VertexAttribute {
            format: gpu::VertexFormat::Float32x2,
            offset: std::mem::offset_of!(Vertex, uv) as u64,
            shader_location: 3,
        },
    ];
    let mut buffers = [
        Some(gpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: gpu::VertexStepMode::Vertex,
            attributes: &attributes[..1 + usize::from(v.uv == Some(0))],
        }),
        Some(gpu::VertexBufferLayout {
            array_stride: 4,
            step_mode: gpu::VertexStepMode::Instance,
            attributes: &gpu::vertex_attr_array![2=>Uint32],
        }),
        Some(gpu::VertexBufferLayout {
            array_stride: size_of::<VertexExt>() as u64,
            step_mode: gpu::VertexStepMode::Vertex,
            attributes: &[gpu::VertexAttribute {
                format: gpu::VertexFormat::Float32x2,
                offset: std::mem::offset_of!(VertexExt, uv1) as u64,
                shader_location: 3,
            }],
        }),
        None,
    ];
    let mut count = 2 + usize::from(v.uv == Some(1));
    if v.skin {
        buffers[count] = Some(crate::skin::vertex_layout());
        count += 1;
    }
    let entry = match (extra.is_some(), v.uv) {
        (_, None) if v.skin => "skinned_solid",
        (_, Some(_)) if v.skin => "skinned_masked",
        (false, None) => "solid",
        (false, Some(_)) => "masked",
        (true, None) => "clustered_solid",
        (true, Some(1)) => "clustered_masked_ext",
        (true, Some(_)) => "clustered_masked",
    };
    let name;
    let entry = if v.morph {
        name = format!("morph_{entry}");
        &name
    } else {
        entry
    };
    device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
        label: Some("cast"),
        layout: Some(&layout),
        vertex: gpu::VertexState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            buffers: if extra.is_some() && !v.skin {
                &[]
            } else {
                &buffers[..count]
            },
        },
        primitive: gpu::PrimitiveState {
            cull_mode: (!v.double).then_some(gpu::Face::Front),
            ..Default::default()
        },
        depth_stencil: Some(gpu::DepthStencilState {
            format: gpu::TextureFormat::Depth24Plus,
            depth_write_enabled: Some(true),
            depth_compare: Some(gpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        fragment: masked.then_some(gpu::FragmentState {
            module,
            entry_point: Some("alpha_test"),
            compilation_options: Default::default(),
            targets: &[],
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}
