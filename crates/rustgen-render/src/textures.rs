use crate::{buffers::Upload, fullscreen::Fullscreen};
use rustgen_core::{Filter, Map, Sampler, Texture, Wrap};
use std::{collections::HashMap, sync::Arc};
use wgpu as gpu;

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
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

struct Location {
    binding: Binding,
    layer: usize,
    rgba: Arc<[u8]>,
    changed: bool,
}

#[derive(Default)]
struct Page {
    shape: Shape,
    ids: Vec<Option<usize>>,
    free: Vec<usize>,
    view: Option<gpu::TextureView>,
}

#[derive(Default)]
pub struct Textures {
    open: HashMap<Shape, Vec<usize>>,
    vacant: Vec<usize>,
    pages: Vec<Page>,
    locations: Vec<Location>,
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
    fn allocate(&mut self, id: usize, t: &Texture, shape: Shape, limit: usize) -> Location {
        let open = self.open.entry(shape).or_default();
        if open.is_empty() {
            let index = self.vacant.pop().unwrap_or_else(|| {
                self.pages.push(Page::default());
                self.pages.len() - 1
            });
            self.pages[index].shape = shape;
            open.push(index);
        }
        let page = *open.last().unwrap();
        let p = &mut self.pages[page];
        let layer = p.free.pop().unwrap_or_else(|| {
            p.ids.push(None);
            p.ids.len() - 1
        });
        p.ids[layer] = Some(id);
        if p.ids.len() == limit && p.free.is_empty() {
            open.pop();
        }
        Location {
            binding: Binding {
                page,
                sampler: t.sampler,
            },
            layer,
            rgba: t.rgba.clone(),
            changed: true,
        }
    }

    fn place(&mut self, textures: &[Texture], limit: usize) -> bool {
        let mut moved = false;
        for (id, t) in textures.iter().enumerate() {
            let shape = Shape::from(t);
            let Some(old) = self.locations.get_mut(id) else {
                let loc = self.allocate(id, t, shape, limit);
                self.locations.push(loc);
                continue;
            };
            let page = old.binding.page;
            if self.pages[page].shape == shape && old.binding.sampler == t.sampler {
                old.changed = !Arc::ptr_eq(&old.rgba, &t.rgba);
                if old.changed {
                    old.rgba = t.rgba.clone();
                }
                continue;
            }
            // Allocate first so even a sampler-only move gets a different layer.
            let loc = self.allocate(id, t, shape, limit);
            let old = std::mem::replace(&mut self.locations[id], loc);
            let p = &mut self.pages[page];
            if p.ids.len() == limit && p.free.is_empty() {
                self.open.entry(p.shape).or_default().push(page);
            }
            p.ids[old.layer] = None;
            p.free.push(old.layer);
            moved = true;
        }
        if moved {
            self.sets.clear();
            self.groups.clear();
            self.open.retain(|_, pages| {
                pages.retain(|&index| {
                    let page = &mut self.pages[index];
                    if page.free.len() != page.ids.len() {
                        return true;
                    }
                    if let Some(view) = page.view.take() {
                        view.texture().destroy();
                    }
                    *page = Page::default();
                    self.vacant.push(index);
                    false
                });
                !pages.is_empty()
            });
        }
        moved
    }

    pub fn changed(&self, map: Map) -> bool {
        self.locations[map.texture.0 as usize].changed
    }

    pub fn sync(
        &mut self,
        textures: &[Texture],
        layout: &gpu::BindGroupLayout,
        upload: &mut Upload<'_>,
    ) -> (bool, bool) {
        let device = upload.device;
        let moved = self.place(textures, device.limits().max_texture_array_layers as usize);
        if !self.locations.iter().any(|loc| loc.changed) {
            return (false, false);
        }
        let mut rebuilt = vec![false; self.pages.len()];
        let mut encoder = device.create_command_encoder(&Default::default());
        for (i, page) in self.pages.iter_mut().enumerate() {
            if page.ids.is_empty() {
                continue;
            }
            let shape = page.shape;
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
            if page
                .view
                .as_ref()
                .is_none_or(|v| v.texture().size() != size)
            {
                rebuilt[i] = true;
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
                page.view = Some(texture.create_view(&gpu::TextureViewDescriptor {
                    dimension: Some(gpu::TextureViewDimension::D2Array),
                    ..Default::default()
                }));
            }
            let texture = page.view.as_ref().unwrap().texture();
            for (layer, &id) in page.ids.iter().enumerate() {
                let Some(id) = id else { continue };
                let loc = &self.locations[id];
                if !rebuilt[i] && !loc.changed {
                    continue;
                }
                let s = loc.binding.sampler;
                self.samplers.entry(s).or_insert_with(|| sampler(device, s));
                let layer = layer as u32;
                let rgba = &loc.rgba;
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
        }
        upload.queue.submit([encoder.finish()]);
        let mut changed = moved;
        for (set, &index) in &self.sets {
            if set.iter().flatten().any(|b| rebuilt[b.page]) {
                self.groups[index] = self.bind(device, layout, set);
                changed = true;
            }
        }
        (moved, changed)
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
        let set = maps.map(|map| map.map(|m| self.locations[m.texture.0 as usize].binding));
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
        self.locations[m.texture.0 as usize].layer as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freed_layers_and_pages_are_reused() {
        let mut cache = Textures::default();
        let texture = |w| Texture::new(w, 1, vec![255; 4 * w as usize], false);
        let mut data = vec![texture(1), texture(1), texture(1)];
        cache.place(&data, 2);
        for w in 2..66 {
            data[0] = texture(w);
            assert!(cache.place(&data, 2));
            assert!(cache.pages.len() <= 4);
            assert_eq!(cache.pages.len() - cache.vacant.len(), 3);
            assert_eq!(cache.open.len(), 2);
        }
        data.push(texture(1));
        cache.place(&data, 2);
        assert_eq!(cache.locations[3].binding.page, 0);
        assert_eq!(cache.locations[3].layer, 0);
        assert_eq!(cache.pages[0].ids.len(), 2);
    }
}
