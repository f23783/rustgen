//! Tarayıcı bağlayıcısı: `bench/web` sayfaları bunu yükler. Sahne verisi JS'ten gelir, böylece three.js ile birebir aynıdır.
#![cfg(target_arch = "wasm32")]
use rustgen_core::{
    Backdrop, Environment, EnvironmentMap, Geometry, Light, Material, NodeId, PerspectiveCamera,
    Scene, Shadow, ToneMapping, Transform,
    glam::{Quat, Vec3},
    material::hex,
};
use rustgen_render::{Renderer, required_limits};
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

/// Tuval, aygıt, çizici ve sahne. Deneme ışıkları: ortam + (3, 5, 2) yönünden güneş.
struct Stage {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    scene: Scene,
    camera: PerspectiveCamera,
    draws: u32,
    shadow_views: u32,
    shadow_draws: u32,
    filtered: u32,
    uploaded: f64,
}

impl Stage {
    async fn new(
        canvas: web_sys::HtmlCanvasElement,
        far: f32,
        ambient: f32,
        sun: f32,
    ) -> Result<Self, JsError> {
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

        let mut scene = Scene::new();
        scene.background = hex(0x101418);
        scene.lights = vec![
            Light::Ambient {
                color: Vec3::ONE,
                intensity: ambient,
            },
            Light::Directional {
                color: Vec3::ONE,
                intensity: sun,
                direction: Vec3::new(3.0, 5.0, 2.0).normalize(),
                shadow: None,
            },
        ];
        let camera = PerspectiveCamera {
            target: Vec3::ZERO,
            ..PerspectiveCamera::new(60.0, width as f32 / height as f32, 0.1, far)
        };
        Ok(Self {
            device,
            queue,
            surface,
            config,
            renderer,
            scene,
            camera,
            draws: 0,
            shadow_views: 0,
            shadow_draws: 0,
            filtered: 0,
            uploaded: 0.0,
        })
    }

    /// `scene.js` içindeki `ENV` dizileri; boş `back` arka planı renk bırakır.
    fn environment(&mut self, hdr: &[u8], light: &[f32], back: &[f32]) -> Result<(), JsError> {
        let map = EnvironmentMap::from_hdr(hdr).map_err(err)?;
        let map = self.scene.add_environment(map);
        // three.js Euler 'XYZ'
        let turn = |x, y, z| {
            Quat::from_rotation_x(x) * Quat::from_rotation_y(y) * Quat::from_rotation_z(z)
        };
        if let &[intensity, x, y, z] = light {
            self.scene.environment = Some(Environment {
                map,
                intensity,
                rotation: turn(x, y, z),
            });
        }
        if let &[intensity, x, y, z, blurriness] = back {
            self.scene.backdrop = Some(Backdrop {
                map,
                intensity,
                rotation: turn(x, y, z),
                blurriness,
            });
        }
        Ok(())
    }

    /// `scene.js` içindeki `SHADOW` dizileri; boş dizi o ışığın gölgesini açmaz.
    fn shadow(&mut self, ids: &[NodeId], sun: &[f32], point: &[f32]) {
        if let &[map, bias, normal_bias, radius, reach] = sun
            && let Some(Light::Directional {
                direction, shadow, ..
            }) = self.scene.lights.get_mut(1)
        {
            *shadow = Some(Shadow {
                map_size: map as u32,
                bias,
                normal_bias,
                radius,
                ..Shadow::around(Vec3::ZERO, reach, *direction)
            });
        }
        if let &[
            x,
            y,
            z,
            intensity,
            distance,
            map,
            bias,
            normal_bias,
            radius,
            near,
        ] = point
        {
            self.scene.lights.push(Light::Point {
                color: Vec3::ONE,
                intensity,
                position: Vec3::new(x, y, z),
                distance,
                decay: 2.0,
                shadow: Some(Shadow {
                    map_size: map as u32,
                    bias,
                    normal_bias,
                    radius,
                    near,
                    ..Shadow::default()
                }),
            });
        }
        for &id in ids {
            self.scene.set_shadow(id, true, true).expect("canlı düğüm");
        }
    }

    /// `mode`: three.js ton eşleme sabiti.
    fn tone(&mut self, mode: u32, exposure: f32) -> Result<(), JsError> {
        self.renderer.tone_mapping =
            ToneMapping::from_three(mode).ok_or_else(|| JsError::new("bilinmeyen ton eşleme"))?;
        self.renderer.exposure = exposure;
        Ok(())
    }

    fn draw(&mut self, eye: Vec3) -> Result<(), JsError> {
        self.scene.update();
        self.camera.position = eye;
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
        (self.shadow_views, self.shadow_draws) = (s.shadow_views, s.shadow_draws);
        self.filtered += u32::from(s.environment_filtered);
        Ok(())
    }
}

/// Nesne başına sekiz sayı: x, y, z, açı x, açı y, hız, geometri, malzeme (bkz. `scene.js`).
const STRIDE: usize = 8;

fn rotation(o: &[f32], t: f32) -> Quat {
    Quat::from_rotation_x(o[3] + t * o[5]) * Quat::from_rotation_y(o[4] + t * o[5] * 0.7)
}

#[wasm_bindgen]
pub struct App {
    stage: Stage,
    ids: Vec<NodeId>,
    data: Vec<f32>,
    dynamic: bool,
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
        let mut stage = Stage::new(canvas, side * 3.0, 0.4, 2.5).await?;
        let scene = &mut stage.scene;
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
        Ok(App {
            stage,
            ids,
            data,
            dynamic,
        })
    }

    /// Bir kare: sahneyi `t` anına taşı, güncelle, çiz.
    pub fn draw(&mut self, t: f32, x: f32, y: f32, z: f32) -> Result<(), JsError> {
        if self.dynamic {
            let data = &self.data;
            self.stage.scene.update_each(&self.ids, |i, tr| {
                tr.rotation = rotation(&data[i * STRIDE..][..STRIDE], t)
            });
        }
        self.stage.draw(Vec3::new(x, y, z))
    }

    pub fn environment(&mut self, hdr: &[u8], light: &[f32], back: &[f32]) -> Result<(), JsError> {
        self.stage.environment(hdr, light, back)
    }
    pub fn tone(&mut self, mode: u32, exposure: f32) -> Result<(), JsError> {
        self.stage.tone(mode, exposure)
    }
    /// Kaç karede harita süzüldü; 1 beklenir.
    #[wasm_bindgen(getter)]
    pub fn filtered(&self) -> u32 {
        self.stage.filtered
    }
    pub fn shadow(&mut self, sun: &[f32], point: &[f32]) {
        self.stage.shadow(&self.ids, sun, point);
    }
    #[wasm_bindgen(getter)]
    pub fn shadow_views(&self) -> u32 {
        self.stage.shadow_views
    }
    #[wasm_bindgen(getter)]
    pub fn shadow_draws(&self) -> u32 {
        self.stage.shadow_draws
    }
    pub async fn visible(&self) -> u32 {
        self.stage.renderer.read_visible_count().await
    }
    #[wasm_bindgen(getter)]
    pub fn draws(&self) -> u32 {
        self.stage.draws
    }
    #[wasm_bindgen(getter)]
    pub fn uploaded(&self) -> f64 {
        self.stage.uploaded
    }
}

/// GLB modeli; `dynamic` ise her düğüm `scene.js`'teki `spin` ile kendi ekseninde döner.
#[cfg(feature = "gltf")]
#[wasm_bindgen]
pub struct Model {
    stage: Stage,
    ids: Vec<NodeId>,
    dynamic: bool,
    warnings: Vec<String>,
}

#[cfg(feature = "gltf")]
#[wasm_bindgen]
impl Model {
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        glb: Vec<u8>,
        far: f32,
        ambient: f32,
        sun: f32,
        dynamic: bool,
    ) -> Result<Model, JsError> {
        let gltf = |e: rustgen_gltf::Error| JsError::new(&format!("{e:?}"));
        let document = rustgen_gltf::Document::parse(&glb, &mut |_| None).map_err(gltf)?;
        drop(glb);
        let images = document
            .images()
            .iter()
            .map(rustgen_gltf::decode)
            .collect::<Result<_, _>>()
            .map_err(gltf)?;
        let mut stage = Stage::new(canvas, far, ambient, sun).await?;
        let loaded = document
            .instantiate(&mut stage.scene, images)
            .map_err(gltf)?;
        Ok(Model {
            stage,
            ids: loaded.nodes.into_iter().flatten().collect(),
            dynamic,
            warnings: loaded.warnings,
        })
    }

    pub fn draw(&mut self, t: f32, x: f32, y: f32, z: f32) -> Result<(), JsError> {
        if self.dynamic {
            self.stage.scene.update_each(&self.ids, |i, tr| {
                tr.rotation = Quat::from_rotation_y(t * (0.5 + (i % 7) as f32 / 7.0))
            });
        }
        self.stage.draw(Vec3::new(x, y, z))
    }

    pub fn environment(&mut self, hdr: &[u8], light: &[f32], back: &[f32]) -> Result<(), JsError> {
        self.stage.environment(hdr, light, back)
    }
    pub fn tone(&mut self, mode: u32, exposure: f32) -> Result<(), JsError> {
        self.stage.tone(mode, exposure)
    }
    /// Kaç karede harita süzüldü; 1 beklenir.
    #[wasm_bindgen(getter)]
    pub fn filtered(&self) -> u32 {
        self.stage.filtered
    }
    pub fn shadow(&mut self, sun: &[f32], point: &[f32]) {
        self.stage.shadow(&self.ids, sun, point);
    }
    #[wasm_bindgen(getter)]
    pub fn shadow_views(&self) -> u32 {
        self.stage.shadow_views
    }
    #[wasm_bindgen(getter)]
    pub fn shadow_draws(&self) -> u32 {
        self.stage.shadow_draws
    }
    pub async fn visible(&self) -> u32 {
        self.stage.renderer.read_visible_count().await
    }
    #[wasm_bindgen(getter)]
    pub fn draws(&self) -> u32 {
        self.stage.draws
    }
    #[wasm_bindgen(getter)]
    pub fn uploaded(&self) -> f64 {
        self.stage.uploaded
    }
    #[wasm_bindgen(getter)]
    pub fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }
}
