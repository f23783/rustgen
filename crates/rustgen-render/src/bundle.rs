use crate::{Buffers, DRAW_SIZE, SceneCache, buffers::Batches, pipeline::DrawPipelines};
use wgpu as gpu;

#[derive(PartialEq)]
pub struct Command {
    pub pipeline: gpu::RenderPipeline,
    pub maps: Option<gpu::BindGroup>,
    pub base: u32,
    pub ext: bool,
    pub skin: bool,
    pub morph: bool,
}

#[derive(Default, PartialEq)]
pub struct Commands {
    pub list: Vec<Command>,
    morph: Option<gpu::BindGroup>,
    skin: Option<(gpu::BindGroup, gpu::Buffer)>,
    pub clusters: Option<crate::clustered::Draws>,
    pub instanced: usize,
}

impl Commands {
    pub fn new(
        b: &Buffers,
        layout: &crate::layout::Layout,
        batch: Option<&crate::clustered::Batch>,
        mut make: impl FnMut(usize, u32, Option<&gpu::BindGroupLayout>) -> Command,
    ) -> Self {
        let mut list = Vec::with_capacity(layout.draws.len() + batch.map_or(0, |b| b.keys.len()));
        for (&key, &base) in layout.variants.iter().zip(&layout.bases) {
            list.push(make(key, base, None));
        }
        let instanced = list.len();
        if let Some(batch) = batch {
            for &key in &batch.keys {
                list.push(make(key, 0, Some(&batch.draws.layout)));
            }
        }
        Self {
            morph: list
                .iter()
                .any(|cmd| cmd.morph)
                .then(|| b.morph.as_ref().unwrap().bind.clone()),
            skin: list.iter().any(|cmd| cmd.skin).then(|| b.skin_draw()),
            list,
            instanced,
            clusters: batch.map(|b| b.draws.clone()),
        }
    }
}

#[derive(Default)]
pub struct Opaque {
    pub bundle: Option<gpu::RenderBundle>,
    commands: Commands,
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
        pipelines: &mut DrawPipelines,
        cache: &SceneCache,
        b: &Buffers,
        bind: &gpu::BindGroup,
    ) -> bool {
        let layout = &cache.layout;
        if layout.draws.is_empty() && cache.clusters.main.is_none() {
            *self = Self::default();
            return false;
        }
        let mut ext = None;
        let commands = Commands::new(
            b,
            layout,
            cache.clusters.main.as_ref(),
            |key, base, clusters| {
                let class = cache.by_key[key & !crate::layout::DEFORM];
                let mut v = class.variant;
                v.morph = key & crate::layout::MORPH != 0;
                v.skin = key & crate::layout::SKIN != 0;
                let pipeline = pipelines.ensure(device, v, false, format, clusters);
                if v.ext && clusters.is_none() && ext.is_none() {
                    ext = b.ext.clone();
                }
                Command {
                    pipeline: pipeline.clone(),
                    maps: class.set.map(|id| cache.textures.groups[id].clone()),
                    base,
                    ext: v.ext && clusters.is_none(),
                    skin: v.skin,
                    morph: v.morph,
                }
            },
        );
        // Replacing visible/indirect storage also replaces the draw bind group.
        let resources = Some((bind.clone(), b.vertices.clone(), b.indices.clone(), ext));
        if self.resources == resources && self.commands == commands {
            return false;
        }
        self.resources = resources;
        self.commands = commands;
        self.bundle = Some(record(
            device,
            b,
            bind,
            &self.commands,
            &b.batches,
            (0, 0),
            Some(format),
        ));
        true
    }
}

pub fn record(
    device: &gpu::Device,
    b: &Buffers,
    bind: &gpu::BindGroup,
    commands: &Commands,
    batches: &Batches,
    offsets: (u32, u32),
    format: Option<gpu::TextureFormat>,
) -> gpu::RenderBundle {
    let colors = [format];
    let shadow = format.is_none();
    let mut encoder = device.create_render_bundle_encoder(&gpu::RenderBundleEncoderDescriptor {
        label: Some(if shadow { "shadow" } else { "opaque and mask" }),
        color_formats: if shadow { &[] } else { &colors },
        depth_stencil: Some(gpu::RenderBundleDepthStencil {
            format: if shadow {
                gpu::TextureFormat::Depth24Plus
            } else {
                gpu::TextureFormat::Depth32Float
            },
            depth_read_only: false,
            stencil_read_only: true,
        }),
        sample_count: 1,
        multiview: None,
    });
    encoder.set_bind_group(0, bind, &[]);
    if commands.instanced != 0 {
        encoder.set_vertex_buffer(0, b.vertices.slice(..));
        encoder.set_index_buffer(b.indices.slice(..), gpu::IndexFormat::Uint32);
    }
    let mut active = None;
    for (g, cmd) in commands.list.iter().enumerate() {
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
        if cmd.morph {
            encoder.set_bind_group(3, commands.morph.as_ref().unwrap(), &[]);
        }
        if cmd.skin {
            let (bind, weights) = commands.skin.as_ref().unwrap();
            encoder.set_bind_group(2, bind, &[]);
            encoder.set_vertex_buffer(2 + u32::from(cmd.ext), weights.slice(..));
        }
        if g < commands.instanced {
            encoder.set_vertex_buffer(
                1,
                batches.visible.slice(u64::from(offsets.1 + cmd.base) * 4..),
            );
            encoder.draw_indexed_indirect(
                &batches.indirect,
                (u64::from(offsets.0) + g as u64) * DRAW_SIZE,
            );
        } else {
            let draws = commands.clusters.as_ref().unwrap();
            if g == commands.instanced {
                encoder.set_index_buffer(draws.indices.slice(..), gpu::IndexFormat::Uint32);
            }
            // Group 1 (maps) can change layout between pipelines.
            encoder.set_bind_group(2, &draws.bind, &[]);
            encoder.draw_indexed(draws.ranges[g - commands.instanced].clone(), 0, 0..1);
        }
    }
    encoder.finish(&Default::default())
}
