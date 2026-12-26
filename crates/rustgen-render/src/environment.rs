mod backdrop;
mod filter;

use crate::buffers::Upload;
use glam::{Mat4, Quat};
use rustgen_core::{Backdrop, Environment, EnvironmentId, EnvironmentMap, Scene};
use wgpu as gpu;

fn settings(device: &gpu::Device) -> gpu::Buffer {
    device.create_buffer(&gpu::BufferDescriptor {
        label: Some("environment settings"),
        size: 80,
        usage: gpu::BufferUsages::UNIFORM | gpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn update(queue: &gpu::Queue, buffer: &gpu::Buffer, rotation: Quat, intensity: f32, blur: f32) {
    let mut values = [0f32; 20];
    // R(q)^T = R(conjugate(q)) for a unit quaternion.
    values[..16].copy_from_slice(&Mat4::from_quat(rotation.conjugate()).to_cols_array());
    values[16] = intensity;
    values[17] = blur;
    queue.write_buffer(buffer, 0, bytemuck::bytes_of(&values));
}

pub struct Lighting {
    settings: gpu::Buffer,
    map: gpu::TextureView,
    sampler: gpu::Sampler,
}

impl Lighting {
    pub fn entries(&self) -> [gpu::BindGroupEntry<'_>; 3] {
        [
            crate::pipeline::buffer(11, &self.settings),
            gpu::BindGroupEntry {
                binding: 12,
                resource: gpu::BindingResource::TextureView(&self.map),
            },
            gpu::BindGroupEntry {
                binding: 13,
                resource: gpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }
}

#[derive(Default)]
struct Map {
    pmrem: Option<gpu::TextureView>,
    sharp: Option<gpu::TextureView>,
    blur_source: Option<gpu::Texture>,
    blurred: Option<(f32, gpu::TextureView)>,
}

impl Map {
    fn prepare(
        &mut self,
        filter: &mut filter::Filter,
        upload: &mut Upload,
        map: &EnvironmentMap,
        light: bool,
        backdrop: Option<f32>,
    ) -> bool {
        let pmrem = light && self.pmrem.is_none();
        let sharp = backdrop == Some(0.) && self.sharp.is_none();
        let blur =
            backdrop.filter(|&b| b > 0. && self.blurred.as_ref().is_none_or(|(old, _)| *old != b));
        if !pmrem && !sharp && blur.is_none() {
            return false;
        }

        // Larger maps would fail validation. Averaging keeps their brightness.
        let limit = upload.device.limits().max_texture_dimension_2d;
        let k = map.width.max(map.height).div_ceil(limit);
        let (width, height) = (map.width.div_ceil(k), map.height.div_ceil(k));
        let lighting_size = filter::lighting_size(width);
        let blur_size = filter::blur_size(width);
        let shared = lighting_size == blur_size;
        let need_source = pmrem && !(shared && self.blur_source.is_some());
        let new_blur = blur.is_some() && self.blur_source.is_none();
        let image = (sharp || need_source || new_blur).then(|| {
            if k > 1 {
                filter::panorama(upload, &map.shrink(k))
            } else {
                filter::panorama(upload, map)
            }
        });
        let mut bake = filter.begin(upload.device);
        if sharp {
            self.sharp = Some(filter::view(&bake.project(
                image.as_ref().unwrap(),
                filter::sharp_size(width, height),
                true,
            )));
        }
        if new_blur {
            self.blur_source = Some(bake.project(image.as_ref().unwrap(), blur_size, false));
        }
        let mut scratch = None;
        if pmrem {
            let source = self
                .blur_source
                .as_ref()
                .filter(|_| shared)
                .unwrap_or_else(|| {
                    scratch.insert(bake.project(image.as_ref().unwrap(), lighting_size, false))
                });
            self.pmrem = Some(bake.pmrem(source));
        }
        if let Some(amount) = blur {
            let next = bake.blur(self.blur_source.as_ref().unwrap(), amount);
            if let Some((_, old)) = self.blurred.replace((amount, next)) {
                old.texture().destroy();
            }
        }
        bake.submit(upload.queue);
        // Explicit destruction is only safe after submission.
        if let Some(tex) = image {
            tex.destroy();
        }
        if let Some(tex) = scratch {
            tex.destroy();
        }
        pmrem
    }
}

// In browsers a dropped texture waits for the garbage collector, and one map can
// hold hundreds of megabytes. Submitted frames keep a destroyed texture alive.
impl Drop for Map {
    fn drop(&mut self) {
        let blurred = self.blurred.as_ref().map(|(_, view)| view);
        for view in [self.pmrem.as_ref(), self.sharp.as_ref(), blurred]
            .into_iter()
            .flatten()
        {
            view.texture().destroy();
        }
        if let Some(source) = &self.blur_source {
            source.destroy();
        }
    }
}

pub struct Environments {
    scene: u64,
    last: Option<(Option<Environment>, Option<Backdrop>, gpu::TextureFormat)>,
    filter: filter::Filter,
    maps: Vec<(EnvironmentId, Map)>,
    pub lighting: Option<Lighting>,
    /// Kept while hidden, so toggling the backdrop compiles nothing.
    sky: Option<backdrop::Sky>,
    show_sky: bool,
}

impl Environments {
    pub fn new(device: &gpu::Device) -> Self {
        Self {
            scene: 0,
            last: None,
            filter: filter::Filter::new(device),
            maps: Vec::with_capacity(2),
            lighting: None,
            sky: None,
            show_sky: false,
        }
    }

    pub fn sky(&self) -> Option<&gpu::RenderBundle> {
        self.sky.as_ref().filter(|_| self.show_sky)?.bundle()
    }

    pub fn sync(
        &mut self,
        scene: &Scene,
        upload: &mut Upload,
        format: gpu::TextureFormat,
        frame: &gpu::Buffer,
    ) -> bool {
        // The frame buffer is stable. Camera and object updates do not affect
        // these bindings or the environment uniforms.
        let state = (scene.environment, scene.backdrop, format);
        if self.scene == scene.id() && self.last == Some(state) {
            return false;
        }
        self.last = Some(state);
        if self.scene != scene.id() {
            self.scene = scene.id();
            self.maps.clear();
        }
        let light = scene.environment.map(|e| e.map);
        let sky = scene.backdrop.map(|e| e.map);
        let mut filtered = false;
        // Two LRU slots. Never evict the other map used in this same frame.
        for id in [light, sky.filter(|id| Some(*id) != light)]
            .into_iter()
            .flatten()
        {
            let mut map = if let Some(i) = self.maps.iter().position(|(key, _)| *key == id) {
                self.maps.remove(i).1
            } else {
                if self.maps.len() == 2 {
                    let i = self
                        .maps
                        .iter()
                        .position(|(key, _)| Some(*key) != light && Some(*key) != sky)
                        .unwrap();
                    self.maps.remove(i);
                }
                Map::default()
            };
            let blur = scene
                .backdrop
                .filter(|b| b.map == id)
                .map(|b| b.blurriness.max(0.));
            filtered |= map.prepare(
                &mut self.filter,
                upload,
                &scene.environments()[id.0 as usize],
                Some(id) == light,
                blur,
            );
            self.maps.push((id, map));
        }
        // Keep only the active Gaussian input for edits to blurriness. Cached
        // results remain usable after dropping the intermediate source cube.
        let editing = scene.backdrop.filter(|b| b.blurriness > 0.).map(|b| b.map);
        for (id, map) in &mut self.maps {
            if Some(*id) != editing
                && let Some(source) = map.blur_source.take()
            {
                source.destroy();
            }
        }
        let get = |id| &self.maps.iter().find(|(key, _)| *key == id).unwrap().1;
        if let Some(e) = scene.environment {
            let map = get(e.map).pmrem.as_ref().unwrap();
            if self.lighting.as_ref().is_none_or(|l| l.map != *map) {
                self.lighting = Some(Lighting {
                    settings: settings(upload.device),
                    map: map.clone(),
                    sampler: self.filter.sampler.clone(),
                });
                upload.rebind = true;
            }
            update(
                upload.queue,
                &self.lighting.as_ref().unwrap().settings,
                e.rotation,
                e.intensity,
                0.,
            );
        } else {
            upload.rebind |= self.lighting.take().is_some();
        }
        if let Some(b) = scene.backdrop {
            let map = get(b.map);
            let view = if b.blurriness > 0. {
                &map.blurred.as_ref().unwrap().1
            } else {
                map.sharp.as_ref().unwrap()
            };
            let sky = self
                .sky
                .get_or_insert_with(|| backdrop::Sky::new(upload.device));
            sky.prepare(upload.device, format, frame, view, &self.filter.sampler);
            update(
                upload.queue,
                &sky.settings,
                b.rotation,
                b.intensity,
                b.blurriness,
            );
        }
        self.show_sky = scene.backdrop.is_some();
        filtered
    }
}

#[cfg(test)]
mod tests;
