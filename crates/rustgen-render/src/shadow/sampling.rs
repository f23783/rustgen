use crate::{
    buffers::{Upload, create_buffer},
    pipeline::buffer,
};
use bytemuck::{Pod, Zeroable};
use rustgen_core::{Light, ShadowView};
use wgpu as gpu;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    matrix: [[f32; 4]; 4],
    bias: f32,
    normal_bias: f32,
    radius: f32,
    intensity: f32,
    near: f32,
    far: f32,
    size: f32,
    layer: i32,
}

struct Maps {
    view: gpu::TextureView,
    layers: Vec<gpu::TextureView>,
    cameras: Vec<Option<(u32, glam::Mat4, glam::Mat4)>>,
    size: u32,
}

impl Maps {
    fn new(device: &gpu::Device, size: u32, count: u32, cube: bool) -> Self {
        let layers = count.max(1) * if cube { 6 } else { 1 };
        assert!(
            layers <= device.limits().max_texture_array_layers,
            "too many shadow layers"
        );
        let texture = device.create_texture(&gpu::TextureDescriptor {
            label: Some("shadow maps"),
            size: gpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: gpu::TextureFormat::Depth24Plus,
            usage: gpu::TextureUsages::TEXTURE_BINDING | gpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&gpu::TextureViewDescriptor {
            dimension: Some(if cube {
                gpu::TextureViewDimension::CubeArray
            } else {
                gpu::TextureViewDimension::D2Array
            }),
            ..Default::default()
        });
        let cameras = vec![None; layers as usize];
        let layers = (0..layers)
            .map(|i| {
                texture.create_view(&gpu::TextureViewDescriptor {
                    dimension: Some(gpu::TextureViewDimension::D2),
                    base_array_layer: i,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Self {
            view,
            layers,
            size,
            cameras,
        }
    }
}

pub struct Target {
    pub camera: ShadowView,
    pub depth: gpu::TextureView,
    pub size: u32,
    pub dirty: bool,
}

pub struct Sampling {
    directional: Maps,
    point: Maps,
    params: gpu::Buffer,
    sampler: gpu::Sampler,
    pub targets: Vec<Target>,
}

impl Sampling {
    pub fn new(device: &gpu::Device) -> Self {
        Self {
            directional: Maps::new(device, 1, 0, false),
            point: Maps::new(device, 1, 0, true),
            params: create_buffer(
                device,
                "shadows",
                size_of::<Params>(),
                gpu::BufferUsages::STORAGE,
            ),
            sampler: device.create_sampler(&gpu::SamplerDescriptor {
                min_filter: gpu::FilterMode::Linear,
                mag_filter: gpu::FilterMode::Linear,
                compare: Some(gpu::CompareFunction::LessEqual),
                ..Default::default()
            }),
            targets: Vec::new(),
        }
    }

    pub fn entries(&self) -> [gpu::BindGroupEntry<'_>; 4] {
        [
            buffer(7, &self.params),
            gpu::BindGroupEntry {
                binding: 8,
                resource: gpu::BindingResource::TextureView(&self.directional.view),
            },
            gpu::BindGroupEntry {
                binding: 9,
                resource: gpu::BindingResource::TextureView(&self.point.view),
            },
            gpu::BindGroupEntry {
                binding: 10,
                resource: gpu::BindingResource::Sampler(&self.sampler),
            },
        ]
    }

    // Called only on light changes. The two arrays have independent lifetimes.
    pub fn sync(&mut self, lights: &[Light], upload: &mut Upload<'_>) {
        let limit = upload.device.limits().max_texture_dimension_2d;
        let mut counts = [0; 2];
        let mut sizes = [1; 2];
        for light in lights {
            if let Some(s) = light.shadow() {
                let k = usize::from(matches!(light, Light::Point { .. }));
                counts[k] += 1;
                sizes[k] = sizes[k].max(s.map_size.min(limit));
            }
        }
        for (k, maps) in [&mut self.directional, &mut self.point]
            .into_iter()
            .enumerate()
        {
            let layers = counts[k].max(1) * if k == 1 { 6 } else { 1 };
            if maps.size != sizes[k] || maps.layers.len() != layers as usize {
                *maps = Maps::new(upload.device, sizes[k], counts[k], k == 1);
                upload.rebind = true;
            } else if counts[k] == 0 {
                // A real 1x1 map may become the unused placeholder.
                maps.cameras.fill(None);
            }
        }

        let mut params = vec![Params::zeroed(); lights.len()];
        let mut views = Vec::with_capacity(6);
        let mut next = [0; 2];
        self.targets.clear();
        for (light, p) in lights.iter().zip(&mut params) {
            let Some(s) = light.shadow() else { continue };
            views.clear();
            light.shadow_views(&mut views);
            let cube = matches!(light, Light::Point { .. });
            let k = usize::from(cube);
            let layer = next[k];
            next[k] += 1;
            let (size, maps) = if cube {
                // A cube array has one edge length for all faces, including PCF.
                (self.point.size, &mut self.point)
            } else {
                (s.map_size.clamp(1, limit), &mut self.directional)
            };
            *p = Params {
                matrix: (views[0].projection * views[0].view).to_cols_array_2d(),
                bias: s.bias,
                normal_bias: s.normal_bias,
                radius: s.radius,
                intensity: s.intensity,
                near: s.near,
                far: match *light {
                    Light::Point { distance, .. } if distance > 0. => distance,
                    _ => s.far,
                },
                size: size as f32,
                layer: layer as i32,
            };
            for (face, &camera) in views.iter().enumerate() {
                // History belongs to the physical layer, independently of the
                // order of directional and point lights in the scene.
                let i = layer * views.len() + face;
                let key = (size, camera.view, camera.projection);
                let dirty = maps.cameras[i].replace(key) != Some(key);
                self.targets.push(Target {
                    camera,
                    depth: maps.layers[i].clone(),
                    size,
                    dirty,
                });
            }
        }
        upload.replace(&mut self.params, &params);
    }
}
