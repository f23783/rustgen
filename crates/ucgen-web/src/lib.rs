//! Tarayıcı bağlayıcısı: `bench/web/ucgen.html` bunu yükler. Sahne verisi JS'ten gelir, böylece three.js ile birebir aynıdır.
#![cfg(target_arch = "wasm32")]
use ucgen_core::{
    Geometry, Light, Material, NodeId, PerspectiveCamera, Scene, Transform,
    glam::{Quat, Vec3},
    material::hex,
};
use ucgen_render::{Renderer, required_limits};
use wasm_bindgen::prelude::*;

/// Nesne başına sekiz sayı: x, y, z, açı x, açı y, hız, geometri, malzeme (bkz. `scene.js`).
const STRIDE: usize = 8;

#[wasm_bindgen]
pub struct App {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    scene: Scene,
    camera: PerspectiveCamera,
    ids: Vec<NodeId>,
    data: Vec<f32>,
    dynamic: bool,
    draws: u32,
    uploaded: f64,
}

fn rotation(o: &[f32], t: f32) -> Quat {
    Quat::from_rotation_x(o[3] + t * o[5]) * Quat::from_rotation_y(o[4] + t * o[5] * 0.7)
}
fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

#[wasm_bindgen]
impl App {
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        data: Vec<f32>,
        side: f32,
        colors: Vec<u32>,
        rough: Vec<f32>,
        metal: Vec<f32>,
        dynamic: bool,
    ) -> Result<App, JsError> {
        let (width, height) = (canvas.width(), canvas.height());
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
            .ok_or_else(|| JsError::new("yüzey desteklenmiyor"))?;
        surface.configure(&device, &config);
        let renderer = Renderer::new(device.clone(), queue.clone(), config.format);

        let mut scene = Scene::with_capacity(data.len() / STRIDE);
        scene.background = hex(0x101418);
        scene.lights = vec![
            Light::Ambient {
                color: Vec3::ONE,
                intensity: 0.4,
            },
            Light::Directional {
                color: Vec3::ONE,
                intensity: 2.5,
                direction: Vec3::new(3.0, 5.0, 2.0).normalize(),
            },
        ];
        let geos = [
            Geometry::cuboid(1.0, 1.0, 1.0),
            Geometry::sphere(0.6, 16, 12),
            Geometry::cone(0.6, 1.2, 16),
            Geometry::torus(0.5, 0.2, 8, 16),
        ]
        .map(|g| scene.add_geometry(g));
        let mats: Vec<_> = colors
            .iter()
            .zip(rough.iter().zip(&metal))
            .map(|(&c, (&r, &m))| {
                scene.add_material(Material {
                    roughness: r,
                    metalness: m,
                    ..Material::standard(hex(c))
                })
            })
            .collect();
        let ids = data
            .chunks_exact(STRIDE)
            .map(|o| {
                let t = Transform {
                    position: Vec3::new(o[0], o[1], o[2]),
                    rotation: rotation(o, 0.0),
                    scale: Vec3::ONE,
                };
                scene.add_mesh(None, t, geos[o[6] as usize], mats[o[7] as usize])
            })
            .collect();
        let camera = PerspectiveCamera {
            target: Vec3::ZERO,
            ..PerspectiveCamera::new(60.0, width as f32 / height as f32, 0.1, side * 3.0)
        };
        Ok(App {
            device,
            queue,
            surface,
            config,
            renderer,
            scene,
            camera,
            ids,
            data,
            dynamic,
            draws: 0,
            uploaded: 0.0,
        })
    }

    /// Bir kare: sahneyi `t` anına taşı, güncelle, çiz.
    pub fn draw(&mut self, t: f32, cam_x: f32, cam_y: f32, cam_z: f32) -> Result<(), JsError> {
        if self.dynamic {
            let data = &self.data;
            self.scene.update_each(&self.ids, |i, tr| {
                tr.rotation = rotation(&data[i * STRIDE..][..STRIDE], t)
            });
        }
        self.scene.update();
        self.camera.position = Vec3::new(cam_x, cam_y, cam_z);
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            other => {
                self.surface.configure(&self.device, &self.config);
                return Err(JsError::new(&format!("kare alınamadı: {other:?}")));
            }
        };
        let s = self.renderer.render(
            &self.scene,
            &self.camera,
            &frame.texture.create_view(&Default::default()),
            (self.config.width, self.config.height),
        );
        self.queue.present(frame);
        (self.draws, self.uploaded) = (s.draw_calls, s.uploaded_bytes as f64);
        Ok(())
    }

    pub async fn visible(&self) -> u32 {
        self.renderer.read_visible_count().await
    }
    #[wasm_bindgen(getter)]
    pub fn draws(&self) -> u32 {
        self.draws
    }
    #[wasm_bindgen(getter)]
    pub fn uploaded(&self) -> f64 {
        self.uploaded
    }
}
