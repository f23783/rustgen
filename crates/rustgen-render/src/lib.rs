//! GPU frustum culling and indexed indirect rendering for rustgen-core scenes.
mod buffers;
mod bundle;
mod cache;
mod cluster;
mod clustered;
mod environment;
mod fullscreen;
mod layout;
mod morph;
mod pipeline;
mod shaders;
mod shadow;
mod skin;
mod textures;
mod transparent;

use buffers::{Buffers, Frame, Upload};
use cache::SceneCache;
use pipeline::{Bindings, Pipelines};
use rustgen_core::{PerspectiveCamera, Scene, ToneMapping};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use wgpu::{
    self as gpu,
    util::{DownloadBuffer, DrawIndexedIndirectArgs},
};

const DRAW_SIZE: u64 = size_of::<DrawIndexedIndirectArgs>() as u64;

#[derive(Debug, Default, Clone, Copy)]
pub struct FrameStats {
    /// Scene draws, excluding mip generation and display conversion.
    pub draw_calls: u32,
    /// Shadow views redrawn this frame.
    pub shadow_views: u32,
    /// Draw commands per shadow view, including cached views.
    pub shadow_draws: u32,
    /// A new opaque/masked render bundle was recorded this frame.
    pub bundle_recorded: bool,
    /// Built a prefiltered lighting map this frame.
    pub environment_filtered: bool,
    /// Scene data sent to the GPU, excluding the fixed frame uniform and GPU copies.
    pub uploaded_bytes: u64,
    pub nodes: u32,
}

/// Which opaque and shadow draw groups use triangle clusters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Clustering {
    /// Combine small groups when there are enough to amortize culling.
    #[default]
    Auto,
    /// Preserve instanced draws for all groups.
    Never,
    /// Combine every eligible group, irrespective of size.
    Always,
}

pub struct Renderer {
    /// Brightness curve for the whole image, background included. Free to change every frame.
    pub tone_mapping: ToneMapping,
    /// Light multiplier before the curve. Ignored by [`ToneMapping::None`], as in three.js.
    pub exposure: f32,
    cluster_cull: Option<clustered::Cull>,
    device: gpu::Device,
    queue: gpu::Queue,
    format: gpu::TextureFormat,
    composite: Option<fullscreen::Composite>,
    opaque: bundle::Opaque,
    transparent: transparent::Transparent,
    pipelines: Pipelines,
    bindings: Bindings,
    buffers: Buffers,
    cache: SceneCache,
    shadows: Option<shadow::Shadows>,
    environments: Option<Box<environment::Environments>>,
    depth: Option<gpu::TextureView>,
    size: (u32, u32),
}

/// Default WebGPU limits with the adapter's full buffer capacities.
pub fn required_limits(adapter: &gpu::Adapter) -> gpu::Limits {
    let limits = adapter.limits();
    gpu::Limits {
        max_buffer_size: limits.max_buffer_size,
        max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
        ..Default::default()
    }
}

/// What a half-float target keeps of a color, like `encode_color` in common.wgsl.
fn stored(color: glam::Vec3) -> glam::Vec3 {
    let c = color.clamp(glam::Vec3::ZERO, glam::Vec3::splat(65504.0));
    // Veltkamp split: rounds to the 11 significant bits of a half.
    let wide = c * 8193.0;
    wide - (wide - c)
}

fn clear_color(linear: glam::Vec3, encode: bool) -> gpu::Color {
    let convert = |v: f32| {
        f64::from(if !encode {
            v
        } else if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(0.41666) - 0.055
        })
    };
    gpu::Color {
        r: convert(linear.x),
        g: convert(linear.y),
        b: convert(linear.z),
        a: 1.0,
    }
}

fn dispatch_size(nodes: u32) -> (u32, u32) {
    dispatch_groups(nodes.div_ceil(64))
}

fn dispatch_groups(groups: u32) -> (u32, u32) {
    let rows = groups.div_ceil(65535).max(1);
    (groups.div_ceil(rows), rows)
}

impl Renderer {
    /// Non-sRGB targets receive shader-encoded sRGB values.
    pub fn new(device: gpu::Device, queue: gpu::Queue, format: gpu::TextureFormat) -> Self {
        let pipelines = Pipelines::new(&device, &queue);
        let buffers = Buffers::new(&device);
        let bindings = pipelines.bind(&device, &buffers, None, None);
        Self {
            tone_mapping: ToneMapping::None,
            exposure: 1.0,
            device,
            queue,
            format,
            composite: None,
            cluster_cull: None,
            opaque: Default::default(),
            transparent: Default::default(),
            pipelines,
            bindings,
            buffers,
            cache: SceneCache::default(),
            shadows: None,
            environments: None,
            depth: None,
            size: (0, 0),
        }
    }

    /// Regroup on the next frame when the clustering policy changes.
    pub fn set_clustering(&mut self, mode: Clustering) {
        if self.cache.clustering != mode {
            self.cache.clustering = mode;
            self.cache.regroup = true;
        }
    }

    fn resize(&mut self, size: (u32, u32)) {
        if self.size == size {
            return;
        }
        self.composite = None;
        self.depth = Some(
            self.device
                .create_texture(&gpu::TextureDescriptor {
                    label: Some("depth"),
                    size: gpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: gpu::TextureDimension::D2,
                    format: gpu::TextureFormat::Depth32Float,
                    usage: gpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default()),
        );
        self.size = size;
    }

    fn cull(&self, encoder: &mut gpu::CommandEncoder, nodes: u32) {
        let bytes = self.cache.layout.draws.len() as u64 * DRAW_SIZE;
        if bytes == 0 {
            return;
        }
        let b = &self.buffers.batches;
        encoder.copy_buffer_to_buffer(&b.reset, 0, &b.indirect, 0, bytes);
        let mut pass = encoder.begin_compute_pass(&gpu::ComputePassDescriptor::default());
        pass.set_pipeline(self.pipelines.cull(&self.buffers));
        pass.set_bind_group(0, &self.bindings.cull, &[]);
        let (x, y) = dispatch_size(nodes);
        pass.dispatch_workgroups(x, y, 1);
    }

    fn draw(
        &self,
        encoder: &mut gpu::CommandEncoder,
        target: &gpu::TextureView,
        background: gpu::Color,
    ) {
        let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("draw"),
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: gpu::Operations {
                    load: gpu::LoadOp::Clear(background),
                    store: gpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                view: self.depth.as_ref().unwrap(),
                depth_ops: Some(gpu::Operations {
                    load: gpu::LoadOp::Clear(1.0),
                    store: gpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        if let Some(bundle) = &self.opaque.bundle {
            pass.execute_bundles([bundle]);
        }
        if let Some(sky) = self.environments.as_ref().and_then(|e| e.sky()) {
            pass.execute_bundles([sky]);
        }
        if self.transparent.calls == 0 {
            return;
        }
        let pipelines = self.pipelines.current();
        let b = &self.buffers;
        pass.set_bind_group(0, &self.bindings.draw, &[]);
        pass.set_vertex_buffer(0, b.vertices.slice(..));
        pass.set_index_buffer(b.indices.slice(..), gpu::IndexFormat::Uint32);
        for run in &self.transparent.runs {
            if run.visible == 0 {
                continue;
            }
            let v = run.class.variant;
            pass.set_pipeline(
                &pipelines.draw[&(v, run.back, gpu::TextureFormat::Rgba16Float, false)],
            );
            if let Some(id) = run.class.set {
                pass.set_bind_group(1, &self.cache.textures.groups[id], &[]);
            }
            if v.morph {
                pass.set_bind_group(3, &b.morph.as_ref().unwrap().bind, &[]);
            }
            if v.skin {
                pass.set_bind_group(2, b.skin.as_ref().unwrap().draw.as_ref().unwrap(), &[]);
                pass.set_vertex_buffer(2 + u32::from(v.ext), b.weights.as_ref().unwrap().slice(..));
            }
            if v.ext {
                pass.set_vertex_buffer(2, b.ext.as_ref().unwrap().slice(..));
            }
            pass.set_vertex_buffer(
                1,
                b.sorted.as_ref().unwrap().slice(u64::from(run.start) * 4..),
            );
            let d = self.cache.geometry_draws[run.geometry as usize];
            pass.draw_indexed(
                d.first_index..d.first_index + d.index_count,
                d.base_vertex,
                0..run.count,
            );
        }
    }

    /// Call scene.update() before submitting each frame.
    pub fn render(
        &mut self,
        scene: &Scene,
        camera: &PerspectiveCamera,
        target: &gpu::TextureView,
        size: (u32, u32),
    ) -> FrameStats {
        self.resize(size);
        let mut upload = Upload {
            device: &self.device,
            queue: &self.queue,
            bytes: 0,
            rebind: false,
        };
        let mut changes =
            self.cache
                .sync(scene, &mut self.buffers, &self.pipelines.maps, &mut upload);
        let blend = !self.cache.layout.transparent.is_empty();
        let format = if blend {
            self.composite.get_or_insert_with(|| {
                fullscreen::Composite::new(&self.device, size, self.format, &self.buffers.frame)
            });
            gpu::TextureFormat::Rgba16Float
        } else {
            self.format
        };
        self.transparent.prepare(
            scene,
            camera,
            &self.cache,
            &changes,
            &mut self.buffers,
            &mut upload,
        );
        upload.rebind |= self.cache.has_shadows != self.shadows.is_some();
        if self.shadows.as_ref().is_some_and(|s| {
            s.skinned != self.buffers.skin.is_some() || s.morph != self.buffers.morph.is_some()
        }) {
            self.shadows = None;
            upload.rebind = true;
        }
        if self.cache.has_shadows {
            self.shadows
                .get_or_insert_with(|| shadow::Shadows::new(&self.device, &self.buffers))
                .sync(
                    scene,
                    &mut changes,
                    &mut self.cache,
                    &mut self.buffers,
                    &self.pipelines,
                    &mut upload,
                );
        } else {
            self.shadows = None;
            self.cache.clusters.shadow = None;
        }
        if (scene.environment.is_some() || scene.backdrop.is_some()) && self.environments.is_none()
        {
            self.environments = Some(Box::new(environment::Environments::new(&self.device)));
        }
        let environment_filtered = self
            .environments
            .as_mut()
            .is_some_and(|e| e.sync(scene, &mut upload, format, &self.buffers.frame));
        if changes.refresh || upload.rebind {
            self.cluster_cull = self.cache.clusters.main.as_ref().map(|batch| {
                self.cache.clusters.bind(
                    &self.device,
                    &self.buffers,
                    self.buffers.frame.as_entire_binding(),
                    batch,
                )
            });
        }
        if upload.rebind {
            self.pipelines.select(
                &self.device,
                self.shadows.is_some(),
                scene.environment.is_some(),
                &self.buffers,
            );
            self.bindings = self.pipelines.bind(
                &self.device,
                &self.buffers,
                self.shadows.as_ref().map(|s| &s.sampling),
                self.environments.as_ref().and_then(|e| e.lighting.as_ref()),
            );
        }
        let pipelines = self.pipelines.current_mut();
        let bundle_recorded = (changes.refresh || upload.rebind)
            && self.opaque.update(
                &self.device,
                format,
                pipelines,
                &self.cache,
                &self.buffers,
                &self.bindings.draw,
            );
        for run in &self.transparent.runs {
            pipelines.ensure(&self.device, run.class.variant, run.back, format, None);
        }
        let encode_srgb = !self.format.has_srgb_suffix();
        let frame = Frame {
            view: camera.view().to_cols_array_2d(),
            projection: camera.projection().to_cols_array_2d(),
            planes: camera.frustum().0.map(|p| p.to_array()),
            nodes: scene.len() as u32,
            light_count: scene.lights.len() as u32,
            encode_srgb: encode_srgb.into(),
            material_count: scene.materials().len() as u32,
            direct: (!blend).into(),
            tone_mapping: self.tone_mapping as u32,
            exposure: self.exposure,
            padding: 0,
        };
        self.queue
            .write_buffer(&self.buffers.frame, 0, bytemuck::bytes_of(&frame));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if (changes.world || changes.morph)
            && let Some(skin) = &self.buffers.skin
        {
            skin.run(&mut encoder, changes.world);
        }
        let (shadow_views, shadow_draws) = self.shadows.as_mut().map_or((0, 0), |s| {
            (s.render(scene, &mut encoder, &mut upload), s.draws())
        });
        self.cull(&mut encoder, frame.nodes);
        if let Some(clusters) = &self.cluster_cull {
            clusters.run(&mut encoder);
        }
        if blend {
            let composite = self.composite.as_ref().unwrap();
            self.draw(
                &mut encoder,
                &composite.view,
                clear_color(stored(scene.background), false),
            );
            composite.resolve(&mut encoder, target);
        } else {
            let background = self
                .tone_mapping
                .apply(stored(scene.background), self.exposure);
            self.draw(&mut encoder, target, clear_color(background, encode_srgb));
        }
        self.queue.submit([encoder.finish()]);
        FrameStats {
            draw_calls: (self.cache.layout.draws.len()
                + self
                    .cache
                    .clusters
                    .main
                    .as_ref()
                    .map_or(0, |b| b.keys.len())
                + self.transparent.calls
                + usize::from(scene.backdrop.is_some())) as u32,
            environment_filtered,
            bundle_recorded,
            shadow_views,
            shadow_draws,
            uploaded_bytes: upload.bytes,
            nodes: frame.nodes,
        }
    }

    /// Visible nodes, counting double-sided transparent instances once.
    /// Clusters skip nodes whose triangles are all degenerate; instanced draws count them.
    pub async fn read_visible_count(&self) -> u32 {
        let bytes = self.cache.layout.draws.len() as u64 * DRAW_SIZE;
        let mut count = self.transparent.count();
        if bytes != 0 {
            count += self
                .read_count(self.buffers.batches.indirect.slice(..bytes))
                .await;
        }
        if let Some(batch) = &self.cache.clusters.main {
            count += self.read_count(batch.seen.slice(..)).await;
        }
        count
    }

    async fn read_count(&self, slice: gpu::BufferSlice<'_>) -> u32 {
        let state = Arc::new(Mutex::new((None, None::<Waker>)));
        let result = state.clone();
        DownloadBuffer::read_buffer(&self.device, &self.queue, &slice, move |data| {
            let count = data.map(|buffer| {
                if buffer.len() == 4 {
                    return u32::from_le_bytes(buffer[..].try_into().unwrap());
                }
                buffer
                    .as_chunks::<{ DRAW_SIZE as usize }>()
                    .0
                    .iter()
                    .map(|draw| u32::from_le_bytes(draw[4..8].try_into().unwrap()))
                    .sum::<u32>()
            });
            let wake = {
                let mut state = result.lock().unwrap();
                state.0 = Some(count);
                state.1.take()
            };
            if let Some(waker) = wake {
                waker.wake();
            }
        });
        #[cfg(not(target_arch = "wasm32"))]
        self.device
            .poll(gpu::PollType::wait_indefinitely())
            .unwrap();
        std::future::poll_fn(|cx| {
            let mut state = state.lock().unwrap();
            if let Some(count) = state.0.take() {
                Poll::Ready(count.unwrap())
            } else {
                state.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::dispatch_size;
    #[test]
    fn stored_colors_are_half_floats() {
        use rustgen_core::environment::{half, unhalf};
        for i in 0..100_000 {
            // Down to the smallest normal half.
            let v = 6.2e-5 * 1.0002f32.powi(i);
            let got = super::stored(glam::Vec3::splat(v)).x;
            assert_eq!(unhalf(half(got)), got, "{v}");
            assert!((got - v.min(65504.0)).abs() <= v / 2048.0, "{v}: {got}");
        }
        assert_eq!(super::stored(glam::Vec3::splat(-1.0)), glam::Vec3::ZERO);
    }
    #[test]
    fn dispatch_covers_row_boundary() {
        for nodes in [1, 64, 65, 65535 * 64, 65535 * 64 + 1, 100_000_000] {
            let (x, y) = dispatch_size(nodes);
            assert!(x <= 65535 && y <= 65535);
            assert!(x * y * 64 >= nodes);
            assert!(x * y * 64 - nodes < y * 64);
        }
    }
}
