use crate::{buffers::Upload, fullscreen::Fullscreen};
use rustgen_core::{Filter, Map, Sampler, Texture, Wrap};
use std::collections::HashMap;
use wgpu as gpu;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Shape {
    width: u32,
    height: u32,
    srgb: bool,
    levels: u32,
}

impl From<&Texture> for Shape {
    fn from(t: &Texture) -> Self {
        Self {
            width: t.width,
            height: t.height,
            srgb: t.srgb,
            levels: if t.sampler.mip.is_some() {
                t.width.max(t.height).ilog2() + 1
            } else {
                1
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Binding {
    page: usize,
    sampler: Sampler,
}
type Set = [Option<Binding>; 5];

#[derive(Default)]
struct Page {
    ids: Vec<usize>,
    view: Option<gpu::TextureView>,
}

#[derive(Default)]
pub struct Textures {
    open: HashMap<Shape, usize>,
    pages: Vec<Page>,
    locations: Vec<(Binding, u32)>,
    samplers: HashMap<Sampler, gpu::Sampler>,
    sets: HashMap<Set, usize>,
    pub groups: Vec<gpu::BindGroup>,
    mips: HashMap<gpu::TextureFormat, Fullscreen>,
    mip_sampler: Option<gpu::Sampler>,
}

pub fn layout(device: &gpu::Device) -> gpu::BindGroupLayout {
    let entries: [_; 10] = std::array::from_fn(|i| gpu::BindGroupLayoutEntry {
        binding: i as u32,
        visibility: gpu::ShaderStages::FRAGMENT,
        count: None,
        ty: if i % 2 == 0 {
            gpu::BindingType::Texture {
                sample_type: gpu::TextureSampleType::Float { filterable: true },
                view_dimension: gpu::TextureViewDimension::D2Array,
                multisampled: false,
            }
        } else {
            gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering)
        },
    });
    device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
        label: Some("maps"),
        entries: &entries,
    })
}

fn sampler(device: &gpu::Device, s: Sampler) -> gpu::Sampler {
    let wrap = |w| match w {
        Wrap::Repeat => gpu::AddressMode::Repeat,
        Wrap::Clamp => gpu::AddressMode::ClampToEdge,
        Wrap::Mirror => gpu::AddressMode::MirrorRepeat,
    };
    let filter = |f| match f {
        Filter::Nearest => gpu::FilterMode::Nearest,
        Filter::Linear => gpu::FilterMode::Linear,
    };
    device.create_sampler(&gpu::SamplerDescriptor {
        address_mode_u: wrap(s.wrap_u),
        address_mode_v: wrap(s.wrap_v),
        mag_filter: filter(s.mag),
        min_filter: filter(s.min),
        mipmap_filter: if s.mip == Some(Filter::Linear) {
            gpu::MipmapFilterMode::Linear
        } else {
            gpu::MipmapFilterMode::Nearest
        },
        ..Default::default()
    })
}

impl Textures {
    // Scene textures are append-only. Existing page and layer numbers never move.
    pub fn append(
        &mut self,
        textures: &[Texture],
        layout: &gpu::BindGroupLayout,
        upload: &mut Upload<'_>,
    ) -> bool {
        if textures.is_empty() {
            return false;
        }
        let device = upload.device;
        let limit = device.limits().max_texture_array_layers as usize;
        let mut dirty = vec![false; self.pages.len()];
        for (id, t) in textures.iter().enumerate().skip(self.locations.len()) {
            let shape = Shape::from(t);
            let page = *self.open.entry(shape).or_insert_with(|| {
                self.pages.push(Page::default());
                dirty.push(false);
                self.pages.len() - 1
            });
            let ids = &mut self.pages[page].ids;
            self.locations.push((
                Binding {
                    page,
                    sampler: t.sampler,
                },
                ids.len() as u32,
            ));
            self.samplers
                .entry(t.sampler)
                .or_insert_with(|| sampler(device, t.sampler));
            ids.push(id);
            dirty[page] = true;
            if ids.len() == limit {
                self.open.remove(&shape);
            }
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        for (i, page) in self.pages.iter_mut().enumerate() {
            if !dirty[i] {
                continue;
            }
            let shape = Shape::from(&textures[page.ids[0]]);
            let format = if shape.srgb {
                gpu::TextureFormat::Rgba8UnormSrgb
            } else {
                gpu::TextureFormat::Rgba8Unorm
            };
            let size = gpu::Extent3d {
                width: shape.width,
                height: shape.height,
                depth_or_array_layers: page.ids.len() as u32,
            };
            let texture = device.create_texture(&gpu::TextureDescriptor {
                label: Some("texture page"),
                size,
                format,
                mip_level_count: shape.levels,
                sample_count: 1,
                dimension: gpu::TextureDimension::D2,
                usage: gpu::TextureUsages::TEXTURE_BINDING
                    | gpu::TextureUsages::COPY_DST
                    | gpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            for (layer, &id) in page.ids.iter().enumerate() {
                let layer = layer as u32;
                let rgba = &textures[id].rgba;
                upload.queue.write_texture(
                    gpu::TexelCopyTextureInfo {
                        origin: gpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: layer,
                        },
                        ..texture.as_image_copy()
                    },
                    rgba,
                    gpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(shape.width * 4),
                        rows_per_image: None,
                    },
                    gpu::Extent3d {
                        depth_or_array_layers: 1,
                        ..size
                    },
                );
                upload.bytes += rgba.len() as u64;
                if shape.levels == 1 {
                    continue;
                }
                let pipeline = self
                    .mips
                    .entry(format)
                    .or_insert_with(|| Fullscreen::new(device, format, "mip"));
                let sampler = self.mip_sampler.get_or_insert_with(|| {
                    device.create_sampler(&gpu::SamplerDescriptor {
                        min_filter: gpu::FilterMode::Linear,
                        ..Default::default()
                    })
                });
                let view = |level| {
                    texture.create_view(&gpu::TextureViewDescriptor {
                        dimension: Some(gpu::TextureViewDimension::D2),
                        base_array_layer: layer,
                        array_layer_count: Some(1),
                        base_mip_level: level,
                        mip_level_count: Some(1),
                        ..Default::default()
                    })
                };
                let mut prev = view(0);
                for level in 1..shape.levels {
                    let next = view(level);
                    let bind = pipeline.bind(
                        device,
                        &prev,
                        gpu::BindGroupEntry {
                            binding: 1,
                            resource: gpu::BindingResource::Sampler(sampler),
                        },
                    );
                    pipeline.draw(&mut encoder, &next, &bind);
                    prev = next;
                }
            }
            page.view = Some(texture.create_view(&gpu::TextureViewDescriptor {
                dimension: Some(gpu::TextureViewDimension::D2Array),
                ..Default::default()
            }));
        }
        upload.queue.submit([encoder.finish()]);
        let mut changed = false;
        for (set, &index) in &self.sets {
            if set.iter().flatten().any(|b| dirty[b.page]) {
                self.groups[index] = self.bind(device, layout, set);
                changed = true;
            }
        }
        changed
    }

    fn bind(
        &self,
        device: &gpu::Device,
        layout: &gpu::BindGroupLayout,
        set: &Set,
    ) -> gpu::BindGroup {
        // Absent maps are specialized away. Fill their required slots from a real map.
        let fallback = *set.iter().flatten().next().unwrap();
        let entries: [_; 10] = std::array::from_fn(|i| {
            let b = set[i / 2].unwrap_or(fallback);
            gpu::BindGroupEntry {
                binding: i as u32,
                resource: if i % 2 == 0 {
                    gpu::BindingResource::TextureView(self.pages[b.page].view.as_ref().unwrap())
                } else {
                    gpu::BindingResource::Sampler(&self.samplers[&b.sampler])
                },
            }
        });
        device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("maps"),
            layout,
            entries: &entries,
        })
    }

    pub fn set(
        &mut self,
        device: &gpu::Device,
        layout: &gpu::BindGroupLayout,
        maps: [Option<Map>; 5],
    ) -> Option<usize> {
        let set = maps.map(|map| map.map(|m| self.locations[m.texture.0 as usize].0));
        if set == [None; 5] {
            return None;
        }
        if let Some(&i) = self.sets.get(&set) {
            return Some(i);
        }
        let id = self.groups.len();
        self.groups.push(self.bind(device, layout, &set));
        self.sets.insert(set, id);
        Some(id)
    }

    pub fn layer(&self, m: Map) -> f32 {
        self.locations[m.texture.0 as usize].1 as f32
    }
}
