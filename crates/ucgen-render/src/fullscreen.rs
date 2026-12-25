use wgpu as gpu;

// Both mip generation and the linear-to-display pass cover a single attachment.
pub struct Fullscreen(pub gpu::RenderPipeline);

impl Fullscreen {
    pub fn new(device: &gpu::Device, format: gpu::TextureFormat, entry: &'static str) -> Self {
        let shader = device.create_shader_module(gpu::include_wgsl!("shaders/fullscreen.wgsl"));
        Self(
            device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: gpu::VertexState {
                    module: &shader,
                    entry_point: Some("screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(gpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: gpu::PipelineCompilationOptions {
                        constants: &[("encode", f64::from(!format.has_srgb_suffix()))],
                        ..Default::default()
                    },
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            }),
        )
    }

    pub fn bind(
        &self,
        device: &gpu::Device,
        view: &gpu::TextureView,
        sampler: Option<&gpu::Sampler>,
    ) -> gpu::BindGroup {
        let entries = [
            gpu::BindGroupEntry {
                binding: 0,
                resource: gpu::BindingResource::TextureView(view),
            },
            gpu::BindGroupEntry {
                binding: 1,
                resource: sampler.map_or(
                    gpu::BindingResource::TextureView(view),
                    gpu::BindingResource::Sampler,
                ),
            },
        ];
        device.create_bind_group(&gpu::BindGroupDescriptor {
            label: None,
            layout: &self.0.get_bind_group_layout(0),
            entries: &entries[..1 + usize::from(sampler.is_some())],
        })
    }

    pub fn draw(
        &self,
        encoder: &mut gpu::CommandEncoder,
        view: &gpu::TextureView,
        group: &gpu::BindGroup,
    ) {
        let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: gpu::Operations {
                    load: gpu::LoadOp::Clear(gpu::Color::BLACK),
                    store: gpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.0);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

pub struct Composite {
    pub view: gpu::TextureView,
    pipeline: Fullscreen,
    bind: gpu::BindGroup,
}

impl Composite {
    pub fn new(device: &gpu::Device, size: (u32, u32), output: gpu::TextureFormat) -> Self {
        let view = device
            .create_texture(&gpu::TextureDescriptor {
                label: Some("linear blend"),
                size: gpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: gpu::TextureDimension::D2,
                format: gpu::TextureFormat::Rgba16Float,
                usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let pipeline = Fullscreen::new(device, output, "resolve");
        let bind = pipeline.bind(device, &view, None);
        Self {
            view,
            pipeline,
            bind,
        }
    }

    pub fn resolve(&self, encoder: &mut gpu::CommandEncoder, target: &gpu::TextureView) {
        self.pipeline.draw(encoder, target, &self.bind);
    }
}
