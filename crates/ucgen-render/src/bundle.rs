use crate::{Buffers, DRAW_SIZE, Pipelines, SceneCache};
use wgpu as gpu;

#[derive(PartialEq)]
struct Command {
    pipeline: gpu::RenderPipeline,
    maps: Option<gpu::BindGroup>,
    base: u32,
    ext: bool,
}

#[derive(Default)]
pub struct Opaque {
    pub bundle: Option<gpu::RenderBundle>,
    commands: Vec<Command>,
    resources: Option<(
        gpu::BindGroup,
        gpu::Buffer,
        gpu::Buffer,
        Option<gpu::Buffer>,
    )>,
}

impl Opaque {
    // Called only when scene layout or GPU resources may have changed. Indirect
    // arguments and node assignments can change without changing the recording.
    pub fn update(
        &mut self,
        device: &gpu::Device,
        format: gpu::TextureFormat,
        pipelines: &mut Pipelines,
        cache: &SceneCache,
        b: &Buffers,
        bind: &gpu::BindGroup,
    ) -> bool {
        let layout = &cache.layout;
        if layout.draws.is_empty() {
            *self = Self::default();
            return false;
        }
        let mut commands = Vec::with_capacity(layout.draws.len());
        let mut ext = None;
        for (&key, &base) in layout.variants.iter().zip(&layout.bases) {
            let class = cache.by_key[key];
            let v = class.variant;
            pipelines.ensure(device, v, false, format);
            if v.ext && ext.is_none() {
                ext = b.ext.clone();
            }
            commands.push(Command {
                pipeline: pipelines.draw[&(v, false, format)].clone(),
                maps: class.set.map(|id| cache.textures.groups[id].clone()),
                base,
                ext: v.ext,
            });
        }
        // Replacing visible/indirect storage also replaces the draw bind group.
        let resources = Some((bind.clone(), b.vertices.clone(), b.indices.clone(), ext));
        if self.resources == resources && self.commands == commands {
            return false;
        }
        self.resources = resources;
        self.commands = commands;
        let mut encoder =
            device.create_render_bundle_encoder(&gpu::RenderBundleEncoderDescriptor {
                label: Some("opaque and mask"),
                color_formats: &[Some(format)],
                depth_stencil: Some(gpu::RenderBundleDepthStencil {
                    format: gpu::TextureFormat::Depth32Float,
                    depth_read_only: false,
                    stencil_read_only: true,
                }),
                sample_count: 1,
                multiview: None,
            });
        encoder.set_bind_group(0, bind, &[]);
        encoder.set_vertex_buffer(0, b.vertices.slice(..));
        encoder.set_index_buffer(b.indices.slice(..), gpu::IndexFormat::Uint32);
        let mut active = None;
        for (g, cmd) in self.commands.iter().enumerate() {
            if active != Some(&cmd.pipeline) {
                encoder.set_pipeline(&cmd.pipeline);
                active = Some(&cmd.pipeline);
                if cmd.ext {
                    encoder.set_vertex_buffer(2, b.ext.as_ref().unwrap().slice(..));
                }
            }
            if let Some(maps) = &cmd.maps {
                encoder.set_bind_group(1, maps, &[]);
            }
            encoder.set_vertex_buffer(1, b.visible.slice(u64::from(cmd.base) * 4..));
            encoder.draw_indexed_indirect(&b.indirect, g as u64 * DRAW_SIZE);
        }
        self.bundle = Some(encoder.finish(&Default::default()));
        true
    }
}
