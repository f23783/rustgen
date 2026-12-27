//! Tarayıcı bağlayıcısı. `api`: `js/` paketinin kullandığı ince köprü. `bench`: `bench/web` sayfalarının Rust'ta süren sahneleri.
#![cfg(target_arch = "wasm32")]
mod api;
#[cfg(feature = "bench")]
mod bench;

use rustgen_core::{PerspectiveCamera, Scene};
use rustgen_render::{FrameStats, Renderer, required_limits};
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

/// Panik, tarayıcıda yalnız "unreachable" görünür; iletisini konsola yaz.
#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&format!("rustgen: {info}").into());
    }));
}

/// Tuval, aygıt ve çizici.
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}

impl Gpu {
    async fn new(canvas: web_sys::HtmlCanvasElement) -> Result<Self, JsError> {
        let (width, height) = (canvas.width().max(1), canvas.height().max(1));
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(err)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(err)?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_limits: required_limits(&adapter),
                ..Default::default()
            })
            .await
            .map_err(err)?;
        let config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| JsError::new("surface not supported"))?;
        surface.configure(&device, &config);
        let renderer = Renderer::new(device.clone(), queue.clone(), config.format);
        Ok(Self {
            device,
            queue,
            surface,
            config,
            renderer,
        })
    }

    fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    fn resize(&mut self, width: u32, height: u32) {
        (self.config.width, self.config.height) = (width.max(1), height.max(1));
        self.surface.configure(&self.device, &self.config);
    }

    fn draw(&mut self, scene: &Scene, camera: &PerspectiveCamera) -> Result<FrameStats, JsError> {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            other => {
                self.surface.configure(&self.device, &self.config);
                return Err(JsError::new(&format!(
                    "could not acquire a frame: {other:?}"
                )));
            }
        };
        let size = self.size();
        let view = frame.texture.create_view(&Default::default());
        let stats = self.renderer.render(scene, camera, &view, size);
        self.queue.present(frame);
        Ok(stats)
    }
}
