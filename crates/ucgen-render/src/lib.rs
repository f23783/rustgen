//! GPU frustum culling and indexed indirect rendering for ucgen-core scenes.
mod buffers;
mod cache;
mod layout;
mod pipeline;

use buffers::{Buffers, Frame, Upload};
use cache::SceneCache;
use pipeline::{Bindings, Pipelines};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use ucgen_core::{PerspectiveCamera, Scene};
use wgpu::{
    self as gpu,
    util::{DownloadBuffer, DrawIndexedIndirectArgs},
};

const DRAW_SIZE: u64 = size_of::<DrawIndexedIndirectArgs>() as u64;

#[derive(Debug, Default, Clone, Copy)]
pub struct FrameStats {
    pub draw_calls: u32,
    /// Scene data sent to the GPU, excluding the fixed frame uniform and GPU copies.
    pub uploaded_bytes: u64,
    pub nodes: u32,
}

pub struct Renderer {
    device: gpu::Device,
    queue: gpu::Queue,
    encode_srgb: bool,
    pipelines: Pipelines,
    bindings: Bindings,
    buffers: Buffers,
    cache: SceneCache,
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

fn clear_color(color: glam::Vec3, encode: bool) -> gpu::Color {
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
        r: convert(color.x),
        g: convert(color.y),
        b: convert(color.z),
        a: 1.0,
    }
}

fn dispatch_size(nodes: u32) -> (u32, u32) {
    let groups = nodes.div_ceil(64);
    let rows = groups.div_ceil(65535).max(1);
    (groups.div_ceil(rows), rows)
}

impl Renderer {
    /// Non-sRGB targets receive shader-encoded sRGB values.
    pub fn new(device: gpu::Device, queue: gpu::Queue, format: gpu::TextureFormat) -> Self {
        let pipelines = Pipelines::new(&device, &queue, format);
        let buffers = Buffers::new(&device);
        let bindings = pipelines.bind(&device, &buffers);
        Self {
            device,
            queue,
            encode_srgb: !format.has_srgb_suffix(),
            pipelines,
            bindings,
            buffers,
            cache: SceneCache::default(),
            depth: None,
            size: (0, 0),
        }
    }

    fn resize(&mut self, size: (u32, u32)) {
        if self.size == size {
            return;
        }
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
        let b = &self.buffers;
        encoder.copy_buffer_to_buffer(&b.reset, 0, &b.indirect, 0, bytes);
        let mut pass = encoder.begin_compute_pass(&gpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipelines.cull);
        pass.set_bind_group(0, &self.bindings.cull, &[]);
        let (x, y) = dispatch_size(nodes);
        pass.dispatch_workgroups(x, y, 1);
    }

    fn draw(
        &self,
        encoder: &mut gpu::CommandEncoder,
        target: &gpu::TextureView,
        background: glam::Vec3,
    ) {
        let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("draw"),
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: gpu::Operations {
                    load: gpu::LoadOp::Clear(clear_color(background, self.encode_srgb)),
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
        let layout = &self.cache.layout;
        if layout.draws.is_empty() {
            return;
        }
        let b = &self.buffers;
        pass.set_bind_group(0, &self.bindings.draw, &[]);
        pass.set_vertex_buffer(0, b.vertices.slice(..));
        pass.set_index_buffer(b.indices.slice(..), gpu::IndexFormat::Uint32);
        let mut active = None;
        for (g, &variant) in layout.variants.iter().enumerate() {
            if active != Some(variant) {
                pass.set_pipeline(&self.pipelines.draw[variant]);
                active = Some(variant);
            }
            let offset = u64::from(layout.bases[g]) * 4;
            pass.set_vertex_buffer(1, b.visible.slice(offset..));
            pass.draw_indexed_indirect(&b.indirect, g as u64 * DRAW_SIZE);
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
        self.cache.sync(scene, &mut self.buffers, &mut upload);
        if upload.rebind {
            self.bindings = self.pipelines.bind(&self.device, &self.buffers);
        }
        let frame = Frame {
            view: camera.view().to_cols_array_2d(),
            projection: camera.projection().to_cols_array_2d(),
            planes: camera.frustum().0.map(|p| p.to_array()),
            nodes: scene.len() as u32,
            light_count: scene.lights.len() as u32,
            encode_srgb: self.encode_srgb.into(),
            padding: 0,
        };
        self.queue
            .write_buffer(&self.buffers.frame, 0, bytemuck::bytes_of(&frame));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.cull(&mut encoder, frame.nodes);
        self.draw(&mut encoder, target, scene.background);
        self.queue.submit([encoder.finish()]);
        FrameStats {
            draw_calls: self.cache.layout.draws.len() as u32,
            uploaded_bytes: upload.bytes,
            nodes: frame.nodes,
        }
    }

    /// Sum the instance counts written by the last culling pass.
    pub async fn read_visible_count(&self) -> u32 {
        let bytes = self.cache.layout.draws.len() as u64 * DRAW_SIZE;
        if bytes == 0 {
            return 0;
        }
        let state = Arc::new(Mutex::new((None, None::<Waker>)));
        let result = state.clone();
        DownloadBuffer::read_buffer(
            &self.device,
            &self.queue,
            &self.buffers.indirect.slice(..bytes),
            move |data| {
                let count = data.map(|buffer| {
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
            },
        );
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
    fn dispatch_covers_row_boundary() {
        for nodes in [1, 64, 65, 65535 * 64, 65535 * 64 + 1, 100_000_000] {
            let (x, y) = dispatch_size(nodes);
            assert!(x <= 65535 && y <= 65535);
            assert!(x * y * 64 >= nodes);
            assert!(x * y * 64 - nodes < y * 64);
        }
    }
}
