mod cast;
mod sampling;

use crate::{
    Buffers, DRAW_SIZE, Frame, Pipelines, SceneCache,
    buffers::{Batches, Upload, create_buffer, grow},
    bundle::{self, Commands},
    cache::Changes,
    dispatch_size,
    pipeline::{bind_cull, buffer},
};
use cast::{CastPipelines, Casters};
use rustgen_core::Scene;
pub use sampling::Sampling;
use wgpu as gpu;

struct Recording {
    cull: gpu::BindGroup,
    clusters: Option<crate::clustered::Cull>,
    bundle: Option<gpu::RenderBundle>,
}

pub struct Shadows {
    pub skinned: bool,
    pub morph: bool,
    pub sampling: Sampling,
    casters: Casters,
    pipelines: CastPipelines,
    cull: gpu::ComputePipeline,
    batches: Batches,
    frames: gpu::Buffer,
    write_frames: bool,
    stride: u64,
    resources: Vec<gpu::Buffer>,
    commands: Commands,
    recordings: Vec<Recording>,
    instances: u32,
}

impl Shadows {
    pub fn new(device: &gpu::Device, b: &Buffers) -> Self {
        let stride = (size_of::<Frame>() as u64).next_multiple_of(u64::from(
            device.limits().min_uniform_buffer_offset_alignment,
        ));
        Self {
            skinned: b.skin.is_some(),
            morph: b.morph.is_some(),
            sampling: Sampling::new(device),
            casters: Casters::new(),
            pipelines: CastPipelines::new(device, b),
            cull: crate::pipeline::cull_pipeline(
                device,
                "cull_shadow",
                b.skin.is_some(),
                b.morph.is_some(),
            ),
            batches: Batches::new(device),
            write_frames: true,
            frames: create_buffer(
                device,
                "shadow cameras",
                stride as usize,
                gpu::BufferUsages::UNIFORM,
            ),
            stride,
            resources: vec![],
            commands: Commands::default(),
            recordings: vec![],
            instances: 0,
        }
    }

    pub fn draws(&self) -> u32 {
        self.commands.list.len() as u32
    }

    pub fn sync(
        &mut self,
        scene: &Scene,
        changes: &mut Changes,
        cache: &mut SceneCache,
        b: &mut Buffers,
        p: &Pipelines,
        upload: &mut Upload<'_>,
    ) {
        let initial = self.sampling.targets.is_empty();
        if initial || changes.lights {
            self.sampling.sync(&scene.lights, upload);
        }
        let views = self.sampling.targets.len() as u32;
        let resized = self.recordings.len() != views as usize;
        let (dirty, regroup) = if initial || changes.structure {
            (true, true)
        } else if changes.materials || changes.textures {
            self.casters
                .update_materials(scene, cache, upload.device, &p.maps, changes.textures)
        } else {
            (false, false)
        };
        if regroup {
            self.casters.group(scene, cache, upload.device, &p.maps);
            let had_clusters = cache.clusters.shadow.is_some();
            if !changes.fallback && !self.casters.cluster(scene, cache, upload) {
                cache.restore_main(scene, b, upload);
                changes.refresh = true;
            }
            changes.refresh |= had_clusters || cache.clusters.shadow.is_some();
            self.batches.update(&self.casters.layout, views, upload);
        } else if resized {
            self.batches
                .reserve(upload.device, &self.casters.layout, views);
        }
        self.write_frames = !changes.morph
            || changes.lights
            || changes.materials
            || changes.refresh
            || regroup
            || resized;
        if dirty || changes.world || changes.morph {
            for t in &mut self.sampling.targets {
                t.dirty = true;
            }
        }
        if resized || regroup || changes.refresh {
            grow(
                upload.device,
                &mut self.frames,
                self.stride * u64::from(views),
            );
            self.record(upload.device, cache, b, p);
        }
    }

    fn offsets(&self, v: u32) -> (u32, u32) {
        (v * self.commands.instanced as u32, v * self.instances)
    }

    fn record(&mut self, device: &gpu::Device, cache: &SceneCache, b: &Buffers, p: &Pipelines) {
        let commands = self
            .pipelines
            .commands(device, &p.maps, &self.casters, cache, b);
        let batches = &self.batches;
        let mut resources = vec![
            self.frames.clone(),
            b.worlds.clone(),
            b.meshes.clone(),
            b.geometries.clone(),
            b.materials.clone(),
            b.vertices.clone(),
            b.indices.clone(),
            batches.node_batch.clone(),
            batches.batch_base.clone(),
            batches.visible.clone(),
            batches.indirect.clone(),
        ];
        if commands.list.iter().any(|cmd| cmd.ext) {
            resources.push(b.ext.clone().unwrap());
        }
        // Culling binds the weights even when no morphed mesh casts a shadow.
        resources.extend(b.morph.as_ref().map(|m| m.state.clone()));
        let views = self.sampling.targets.len();
        let instances = self.casters.layout.instances;
        if self.resources == resources
            && self.commands == commands
            && self.recordings.len() == views
            && self.instances == instances
        {
            return;
        }
        self.resources = resources;
        self.commands = commands;
        self.instances = instances;
        self.recordings.clear();
        for v in 0..views {
            let frame = || {
                gpu::BindingResource::Buffer(gpu::BufferBinding {
                    buffer: &self.frames,
                    offset: v as u64 * self.stride,
                    size: gpu::BufferSize::new(size_of::<Frame>() as u64),
                })
            };
            let cull = bind_cull(device, &self.cull, b, batches, frame());
            let bundle = (!self.commands.list.is_empty()).then(|| {
                let bind = device.create_bind_group(&gpu::BindGroupDescriptor {
                    label: Some("cast"),
                    layout: &self.pipelines.layout,
                    entries: &[
                        gpu::BindGroupEntry {
                            binding: 0,
                            resource: frame(),
                        },
                        buffer(1, &b.worlds),
                        buffer(2, &b.meshes),
                        buffer(3, &b.materials),
                    ],
                });
                bundle::record(
                    device,
                    b,
                    &bind,
                    &self.commands,
                    batches,
                    self.offsets(v as u32),
                    None,
                )
            });
            let clusters = cache
                .clusters
                .shadow
                .as_ref()
                .map(|batch| cache.clusters.bind(device, b, frame(), batch));
            self.recordings.push(Recording {
                cull,
                clusters,
                bundle,
            });
        }
    }

    pub fn render(
        &mut self,
        scene: &Scene,
        encoder: &mut gpu::CommandEncoder,
        upload: &mut Upload<'_>,
    ) -> u32 {
        let mut updated = 0;
        let draws = self.commands.instanced as u32;
        let bytes = u64::from(draws) * DRAW_SIZE;
        let (x, y) = dispatch_size(scene.len() as u32);
        for (v, (target, record)) in self
            .sampling
            .targets
            .iter_mut()
            .zip(&self.recordings)
            .enumerate()
        {
            if !target.dirty {
                continue;
            }
            target.dirty = false;
            updated += 1;
            let v = v as u32;
            if self.write_frames {
                let camera = target.camera;
                let frame = Frame {
                    view: camera.view.to_cols_array_2d(),
                    projection: camera.projection.to_cols_array_2d(),
                    planes: camera.frustum.0.map(|p| p.to_array()),
                    nodes: scene.len() as u32,
                    // Element offsets for cull_shadow. Storage bindings start at zero.
                    light_count: v * draws,
                    encode_srgb: v * self.instances,
                    material_count: scene.materials().len() as u32,
                    ..bytemuck::Zeroable::zeroed()
                };
                upload.write(&self.frames, self.stride * u64::from(v), &[frame]);
            }
            if bytes != 0 {
                encoder.copy_buffer_to_buffer(
                    &self.batches.reset,
                    0,
                    &self.batches.indirect,
                    u64::from(v) * bytes,
                    bytes,
                );
            }
            if x != 0 && bytes != 0 {
                let mut pass = encoder.begin_compute_pass(&gpu::ComputePassDescriptor::default());
                pass.set_pipeline(&self.cull);
                pass.set_bind_group(0, &record.cull, &[]);
                pass.dispatch_workgroups(x, y, 1);
            }
            if let Some(clusters) = &record.clusters {
                clusters.run(encoder);
            }
            let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(gpu::Operations {
                        load: gpu::LoadOp::Clear(1.),
                        store: gpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            let size = target.size as f32;
            pass.set_viewport(0., 0., size, size, 0., 1.);
            if let Some(bundle) = &record.bundle {
                pass.execute_bundles([bundle]);
            }
        }
        updated
    }
}
