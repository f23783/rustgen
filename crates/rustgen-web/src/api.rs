//! `js/src/bridge.js`'in karşı ucu. Kayıtlar ortak ara bellekte 32 bitlik sözcükler olarak gelir; düzenleri iki tarafta aynı sabitlerle yazılıdır.
use crate::{Gpu, err};
use rustgen_core::{
    Alpha, Backdrop, Environment, EnvironmentId, EnvironmentMap, Filter, Geometry, GeometryId,
    Light, Map, Material, MaterialId, NONE, NodeId, PerspectiveCamera, Sampler, Scene, Shading,
    Shadow, Side, Texture, TextureId, ToneMapping, Transform, Vertex, VertexExt, Wrap,
    environment::half,
    glam::{Quat, Vec3},
};
use rustgen_render::FrameStats;
use std::sync::Arc;
use wasm_bindgen::prelude::*;

const ADD: usize = 15;
const MOVE: usize = 11;
const MATERIAL: usize = 56;
const LIGHT: usize = 22;
/// Ebeveyn aynı partideki bir düğümdür; kalan bitler sırası.
const BATCH: u32 = 1 << 31;

fn vec3(w: &[u32]) -> Vec3 {
    Vec3::new(
        f32::from_bits(w[0]),
        f32::from_bits(w[1]),
        f32::from_bits(w[2]),
    )
}

/// Dört açının sinüs ve kosinüsü (cephes çokterimlileri, |x| < 1000 için ~1 ulp). Dalsız: derleyici SIMD'ye çevirir.
fn sin_cos(x: [f32; 4]) -> ([f32; 4], [f32; 4]) {
    use std::f32::consts::FRAC_2_PI;
    let (mut sin, mut cos) = ([0.0; 4], [0.0; 4]);
    for i in 0..4 {
        // Çeyrek tur sayısı: 1,5·2²³ eklemek en yakın tam sayıya yuvarlar.
        let rounded = x[i] * FRAC_2_PI + 12_582_912.0;
        let quarter = rounded.to_bits();
        let q = rounded - 12_582_912.0;
        let r = ((x[i] - q * 1.570_312_5) - q * 4.837_513e-4) - q * 7.549_79e-8;
        let r2 = r * r;
        let s = ((-1.951_529_6e-4 * r2 + 8.332_161e-3) * r2 - 1.666_665_5e-1) * r2 * r + r;
        let c = ((2.443_315_7e-5 * r2 - 1.388_731_6e-3) * r2 + 4.166_664_6e-2) * r2 * r2 - 0.5 * r2
            + 1.0;
        let odd = (quarter & 1).wrapping_neg();
        let (s, c) = (s.to_bits(), c.to_bits());
        sin[i] = f32::from_bits((s & !odd | c & odd) ^ (quarter & 2) << 30);
        cos[i] = f32::from_bits((c & !odd | s & odd) ^ (quarter.wrapping_add(1) & 2) << 30);
    }
    (sin, cos)
}

/// `kind`: 0 dördey, 1–6 three.js Euler sırası (`ORDERS`). Formüller three.js `Quaternion.setFromEuler`.
fn rotation(kind: u32, w: &[u32]) -> Quat {
    let v = vec3(w);
    if kind == 0 {
        return Quat::from_xyzw(v.x, v.y, v.z, f32::from_bits(w[3]));
    }
    let ([s1, s2, s3, _], [c1, c2, c3, _]) = sin_cos([v.x * 0.5, v.y * 0.5, v.z * 0.5, 0.0]);
    // Sıranın etkisi yalnız dört işarettir.
    let sign = |plus: u32| if plus >> kind & 1 != 0 { 1.0 } else { -1.0 };
    let (x, y) = (
        sign(1 << 1 | 1 << 2 | 1 << 5),
        sign(1 << 3 | 1 << 4 | 1 << 5),
    );
    let (z, w) = (
        sign(1 << 1 | 1 << 3 | 1 << 6),
        sign(1 << 2 | 1 << 4 | 1 << 6),
    );
    Quat::from_xyzw(
        s1 * c2 * c3 + x * (c1 * s2 * s3),
        c1 * s2 * c3 + y * (s1 * c2 * s3),
        c1 * c2 * s3 + z * (s1 * s2 * c3),
        c1 * c2 * c3 + w * (s1 * s2 * s3),
    )
}

fn transform(kind: u32, w: &[u32]) -> Transform {
    Transform {
        position: vec3(w),
        rotation: rotation(kind, &w[3..]),
        scale: vec3(&w[7..]),
    }
}

/// Paylaşılan geometri: glTF'ten gelir, JS'e ancak istenirse kopyalanır.
#[wasm_bindgen]
pub struct NativeGeometry(Arc<Geometry>);

#[wasm_bindgen]
impl NativeGeometry {
    pub fn position(&self) -> Vec<f32> {
        self.0.vertices.iter().flat_map(|v| v.position).collect()
    }
    pub fn normal(&self) -> Vec<f32> {
        self.0.vertices.iter().flat_map(|v| v.normal).collect()
    }
    pub fn uv(&self) -> Vec<f32> {
        self.0.vertices.iter().flat_map(|v| v.uv).collect()
    }
    pub fn extended(&self) -> bool {
        !self.0.ext.is_empty()
    }
    pub fn uv1(&self) -> Vec<f32> {
        self.0.ext.iter().flat_map(|v| v.uv1).collect()
    }
    pub fn color(&self) -> Vec<f32> {
        self.0.ext.iter().flat_map(|v| v.color).collect()
    }
    pub fn tangent(&self) -> Vec<f32> {
        self.0.ext.iter().flat_map(|v| v.tangent).collect()
    }
    pub fn index(&self) -> Vec<u32> {
        self.0.indices.clone()
    }
}

/// Çözülmüş RGBA8 görüntü. JS'te `texture.image` olarak durur; pikselleri sahneyle ortaktır.
#[wasm_bindgen]
pub struct NativeImage {
    width: u32,
    height: u32,
    rgba: Arc<[u8]>,
}

#[wasm_bindgen]
impl NativeImage {
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.width
    }
    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.height
    }
    /// Piksellerin kopyası.
    #[wasm_bindgen(getter)]
    pub fn data(&self) -> Vec<u8> {
        self.rgba.to_vec()
    }
}

/// PNG ya da JPEG.
#[wasm_bindgen]
pub fn decode_image(bytes: Vec<u8>) -> Result<NativeImage, JsError> {
    let mime = String::new();
    let image = rustgen_gltf::decode(&rustgen_gltf::EncodedImage { mime, bytes }).map_err(gltf)?;
    Ok(NativeImage {
        width: image.width,
        height: image.height,
        rgba: image.rgba.into(),
    })
}

/// Radiance `.hdr`: RGBA yarım kesinlik, satırlar yukarıdan aşağı.
#[wasm_bindgen]
pub struct NativeHdr(EnvironmentMap);

#[wasm_bindgen]
pub fn decode_hdr(bytes: &[u8]) -> Result<NativeHdr, JsError> {
    EnvironmentMap::from_hdr(bytes).map(NativeHdr).map_err(err)
}

#[wasm_bindgen]
impl NativeHdr {
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.0.width
    }
    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.0.height
    }
    pub fn data(&self) -> Vec<u16> {
        self.0.texels.as_flattened().to_vec()
    }
}

fn flip<T: Clone>(rows: &[T], stride: usize) -> Vec<T> {
    rows.chunks_exact(stride).rev().flatten().cloned().collect()
}

/// `format`: `bridge.js` içindeki `format()`.
fn texture(width: u32, height: u32, rgba: Arc<[u8]>, format: u32) -> Texture {
    let bit = |b: u32| format & b != 0;
    let wrap = |v| [Wrap::Repeat, Wrap::Clamp, Wrap::Mirror][(v & 3) as usize];
    let filter = |linear| {
        if linear {
            Filter::Linear
        } else {
            Filter::Nearest
        }
    };
    let rgba = if bit(512) {
        flip(&rgba, width as usize * 4).into()
    } else {
        rgba
    };
    Texture {
        sampler: Sampler {
            wrap_u: wrap(format),
            wrap_v: wrap(format >> 2),
            mag: filter(bit(16)),
            min: filter(bit(32)),
            mip: bit(64).then(|| filter(bit(128))),
        },
        ..Texture::new(width, height, rgba, bit(256))
    }
}

fn material(w: &[u32]) -> Material {
    let f = |i: usize| f32::from_bits(w[i]);
    let bits = w[1];
    let map = |slot: usize| {
        let w = &w[16 + slot * 8..][..8];
        (w[0] != NONE).then(|| Map {
            uv_set: w[1],
            transform: [vec3(&w[2..]).to_array(), vec3(&w[5..]).to_array()],
            ..Map::new(TextureId(w[0]))
        })
    };
    Material {
        shading: if bits & 1 != 0 {
            Shading::Basic
        } else {
            Shading::Standard
        },
        side: if bits & 2 != 0 {
            Side::Double
        } else {
            Side::Front
        },
        color: vec3(&w[3..]),
        emissive: vec3(&w[6..]),
        roughness: f(9),
        metalness: f(10),
        opacity: f(11),
        alpha: match bits >> 2 & 3 {
            0 => Alpha::Opaque,
            1 => Alpha::Mask(f(2)),
            _ => Alpha::Blend,
        },
        color_map: map(0),
        metal_rough_map: map(1),
        normal_map: map(2),
        normal_scale: [f(12), f(13)],
        occlusion_map: map(3),
        occlusion_strength: f(14),
        emissive_map: map(4),
        vertex_colors: bits & 16 != 0,
        flat_shading: bits & 32 != 0,
    }
}

/// `material`'in tersi: glTF malzemesini JS'e aynı düzende verir. İlk sözcük boştur.
fn material_words(m: &Material) -> Vec<u32> {
    let mut w = vec![0; MATERIAL];
    let alpha = match m.alpha {
        Alpha::Opaque => 0,
        Alpha::Mask(t) => {
            w[2] = t.to_bits();
            1
        }
        Alpha::Blend => 2,
    };
    w[1] = u32::from(m.shading == Shading::Basic)
        | u32::from(m.side == Side::Double) << 1
        | alpha << 2
        | u32::from(m.vertex_colors) << 4
        | u32::from(m.flat_shading) << 5;
    let values = [m.color.to_array(), m.emissive.to_array()];
    for (w, v) in w[3..].iter_mut().zip(values.as_flattened().iter().chain(&[
        m.roughness,
        m.metalness,
        m.opacity,
        m.normal_scale[0],
        m.normal_scale[1],
        m.occlusion_strength,
    ])) {
        *w = v.to_bits();
    }
    for (w, map) in w[16..].as_chunks_mut::<8>().0.iter_mut().zip(m.maps()) {
        w[0] = map.map_or(NONE, |m| m.texture.0);
        if let Some(map) = map {
            w[1] = map.uv_set;
            for (w, v) in w[2..].iter_mut().zip(map.transform.as_flattened()) {
                *w = v.to_bits();
            }
        }
    }
    w
}

fn light(w: &[u32; LIGHT]) -> Light {
    let f = |i: usize| f32::from_bits(w[i]);
    let color = vec3(&w[1..]);
    let shadow = (w[9] != 0).then(|| Shadow {
        map_size: w[10],
        bias: f(11),
        normal_bias: f(12),
        radius: f(13),
        intensity: f(14),
        near: f(15),
        far: f(16),
        position: vec3(&w[17..]),
        half_extent: [f(20), f(21)],
    });
    match w[0] {
        0 => Light::Ambient {
            color,
            intensity: 1.0,
        },
        1 => Light::Directional {
            color,
            intensity: 1.0,
            direction: vec3(&w[4..]),
            shadow,
        },
        _ => Light::Point {
            color,
            intensity: 1.0,
            position: vec3(&w[4..]),
            distance: f(7),
            decay: f(8),
            shadow,
        },
    }
}

/// Bir JS `Scene`'inin çekirdekteki karşılığı.
#[wasm_bindgen]
#[derive(Default)]
pub struct NativeScene {
    scene: Scene,
    /// JS'in bildiği numara (`NodeId::index`) → tutamaç
    nodes: Vec<Option<NodeId>>,
    stage: Vec<u32>,
}

impl NativeScene {
    fn node(&self, id: u32) -> Result<NodeId, JsError> {
        self.nodes
            .get(id as usize)
            .copied()
            .flatten()
            .ok_or_else(|| JsError::new("geçersiz düğüm"))
    }
    /// Numarayı JS verir. Hatalı bir kaynak sırayı atlatabilir; arası boş doldurulur.
    fn put_texture(&mut self, id: u32, texture: Texture) {
        while self.scene.textures().len() <= id as usize {
            self.scene
                .add_texture(Texture::new(1, 1, vec![255; 4], false));
        }
        self.scene.set_texture(TextureId(id), texture);
    }
    fn put_geometry(&mut self, id: u32, geometry: Arc<Geometry>) {
        while self.scene.geometries().len() <= id as usize {
            self.scene
                .add_geometry(Geometry::new(Vec::new(), Vec::new()));
        }
        self.scene.set_geometry(GeometryId(id), geometry);
    }
}

#[wasm_bindgen]
impl NativeScene {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Ara belleğin adresi; en az `words` sözcük. İçindekiler korunur.
    pub fn reserve(&mut self, words: usize) -> usize {
        if self.stage.len() < words {
            self.stage.resize(words, 0);
        }
        self.stage.as_ptr() as usize
    }

    /// Kayıt: ebeveyn, geometri, malzeme, bayraklar, dönüş türü, konum, dönüş, ölçek. Yeni numaraları başa yazar.
    pub fn add(&mut self, count: usize) -> Result<(), JsError> {
        for i in 0..count {
            let w: [u32; ADD] = self.stage[i * ADD..][..ADD].try_into().unwrap();
            let parent = match w[0] {
                NONE => None,
                // Daha önceki kayıtların numarası, okunmuş alanın üstüne yazılmıştır.
                p if p & BATCH != 0 => Some(self.node(self.stage[(p & !BATCH) as usize])?),
                p => Some(self.node(p)?),
            };
            let id = self.scene.add_mesh(
                parent,
                transform(w[4], &w[5..]),
                GeometryId(w[1]),
                MaterialId(w[2]),
            );
            let index = id.index();
            if index as usize >= self.nodes.len() {
                self.nodes.resize(index as usize + 1, None);
            }
            self.nodes[index as usize] = Some(id);
            self.stage[i] = index;
            self.flags(id, w[3])?;
        }
        Ok(())
    }

    fn flags(&mut self, id: NodeId, flags: u32) -> Result<(), JsError> {
        let bit = |b| flags & b != 0;
        self.scene
            .set_visible(id, bit(1))
            .and_then(|()| self.scene.set_shadow(id, bit(2), bit(4)))
            .map_err(|e| JsError::new(&format!("{e:?}")))
    }

    /// Alt ağaçlarıyla siler; silinen numaraları ara belleğe yazar, sayısını döndürür.
    pub fn remove(&mut self, count: usize) -> Result<usize, JsError> {
        let ids = self.stage[..count]
            .iter()
            .map(|&id| self.node(id))
            .collect::<Result<Vec<_>, _>>()?;
        self.stage.clear();
        let (nodes, stage) = (&mut self.nodes, &mut self.stage);
        self.scene
            .remove_many(&ids, |id| {
                nodes[id.index() as usize] = None;
                stage.push(id.index());
            })
            .map_err(|e| JsError::new(&format!("{e:?}")))
    }

    pub fn set_parents(&mut self, count: usize) -> Result<(), JsError> {
        let moves = self.stage[..count * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|w| {
                let parent = (w[1] != NONE).then(|| self.node(w[1])).transpose()?;
                Ok((self.node(w[0])?, parent))
            })
            .collect::<Result<Vec<_>, JsError>>()?;
        self.scene
            .set_parents(&moves)
            .map_err(|e| JsError::new(&format!("{e:?}")))
    }

    pub fn set_meshes(&mut self, count: usize) -> Result<(), JsError> {
        for i in 0..count {
            let [id, g, m] = self.stage[i * 3..][..3].try_into().unwrap();
            let id = self.node(id)?;
            self.scene
                .set_mesh(id, GeometryId(g), MaterialId(m))
                .map_err(|e| JsError::new(&format!("{e:?}")))?;
        }
        Ok(())
    }

    pub fn set_flags(&mut self, count: usize) -> Result<(), JsError> {
        for i in 0..count {
            let [id, flags] = self.stage[i * 2..][..2].try_into().unwrap();
            let id = self.node(id)?;
            self.flags(id, flags)?;
        }
        Ok(())
    }

    pub fn set_transforms(&mut self, count: usize) -> Result<(), JsError> {
        for w in self.stage[..count * MOVE].as_chunks::<MOVE>().0.iter() {
            let id = self.node(w[0] & 0x0fff_ffff)?;
            *self.scene.transform_mut(id) = transform(w[0] >> 28, &w[1..]);
        }
        Ok(())
    }

    pub fn set_materials(&mut self, count: usize) {
        // Yeni numaralar sırayla verilir ama kirli listesi onları karışık getirebilir.
        for w in self.stage[..count * MATERIAL]
            .as_chunks::<MATERIAL>()
            .0
            .iter()
        {
            while self.scene.materials().len() <= w[0] as usize {
                self.scene.add_material(Material::standard(Vec3::ONE));
            }
            *self.scene.material_mut(MaterialId(w[0])) = material(w);
        }
    }

    pub fn set_lights(&mut self, count: usize) {
        self.scene.lights.clear();
        self.scene.lights.extend(
            self.stage[..count * LIGHT]
                .as_chunks::<LIGHT>()
                .0
                .iter()
                .map(light),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_geometry(
        &mut self,
        id: u32,
        position: &[f32],
        normal: Option<Vec<f32>>,
        uv: Option<Vec<f32>>,
        uv1: Option<Vec<f32>>,
        color: Option<Vec<f32>>,
        tangent: Option<Vec<f32>>,
        index: Option<Vec<u32>>,
    ) -> Result<(), JsError> {
        let count = position.len() / 3;
        let short = |values: &Option<Vec<f32>>, size| {
            values.as_ref().is_some_and(|v| v.len() < count * size)
        };
        if [
            (&normal, 3),
            (&uv, 2),
            (&uv1, 2),
            (&color, 4),
            (&tangent, 4),
        ]
        .iter()
        .any(|&(v, size)| short(v, size))
        {
            return Err(JsError::new("geometri niteliklerinin uzunluğu farklı"));
        }
        fn at<const N: usize>(values: &Option<Vec<f32>>, i: usize, missing: [f32; N]) -> [f32; N] {
            values
                .as_ref()
                .map_or(missing, |v| v[i * N..][..N].try_into().unwrap())
        }
        let vertices: Vec<_> = position
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .map(|(i, p)| Vertex {
                position: *p,
                normal: at(&normal, i, [0.0; 3]),
                uv: at(&uv, i, [0.0; 2]),
            })
            .collect();
        let count = vertices.len() as u32;
        let mut indices = index.unwrap_or_else(|| (0..count).collect());
        indices.truncate(indices.len() / 3 * 3);
        if indices.iter().any(|&i| i >= count) {
            return Err(JsError::new("indeks köşe sayısını aşıyor"));
        }
        let mut geometry = Geometry::new(vertices, indices);
        if uv1.is_some() || color.is_some() || tangent.is_some() {
            geometry.ext = (0..count as usize)
                .map(|i| VertexExt {
                    tangent: at(&tangent, i, [0.0; 4]),
                    color: at(&color, i, [1.0; 4]),
                    uv1: at(&uv1, i, [0.0; 2]),
                })
                .collect();
        }
        self.put_geometry(id, Arc::new(geometry));
        Ok(())
    }
    pub fn share_geometry(&mut self, id: u32, geometry: &NativeGeometry) {
        self.put_geometry(id, geometry.0.clone());
    }
    pub fn clear_geometry(&mut self, id: u32) {
        self.put_geometry(id, Arc::new(Geometry::new(Vec::new(), Vec::new())));
    }

    pub fn set_texture(
        &mut self,
        id: u32,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        format: u32,
    ) -> Result<(), JsError> {
        if rgba.is_empty() || rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
            return Err(JsError::new("dokunun boyutu ile verisi uyuşmuyor"));
        }
        self.put_texture(id, texture(width, height, rgba.into(), format));
        Ok(())
    }
    pub fn share_texture(&mut self, id: u32, image: &NativeImage, format: u32) {
        let t = texture(image.width, image.height, image.rgba.clone(), format);
        self.put_texture(id, t);
    }
    pub fn clear_texture(&mut self, id: u32) {
        self.put_texture(id, Texture::new(1, 1, vec![255; 4], false));
    }

    /// `up`: ilk satır haritanın altıdır (three.js `flipY = false`).
    pub fn add_environment(
        &mut self,
        width: u32,
        height: u32,
        data: &[u16],
        up: bool,
    ) -> Result<u32, JsError> {
        let texels: Vec<[u16; 4]> = data.as_chunks().0.to_vec();
        self.environment(width, height, texels, up)
    }
    pub fn add_environment_rgba(
        &mut self,
        width: u32,
        height: u32,
        data: &[u8],
        srgb: bool,
        up: bool,
    ) -> Result<u32, JsError> {
        let table: Vec<u16> = (0..256)
            .map(|v| {
                half(if srgb {
                    rustgen_core::material::hex(v).z
                } else {
                    v as f32 / 255.0
                })
            })
            .collect();
        let one = half(1.0);
        let texels = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let [r, g, b] = [p[0], p[1], p[2]].map(|v| table[v as usize]);
                [r, g, b, one]
            })
            .collect();
        self.environment(width, height, texels, up)
    }
    fn environment(
        &mut self,
        width: u32,
        height: u32,
        texels: Vec<[u16; 4]>,
        up: bool,
    ) -> Result<u32, JsError> {
        if texels.is_empty() || texels.len() as u64 != u64::from(width) * u64::from(height) {
            return Err(JsError::new(
                "ortam haritasının boyutu ile verisi uyuşmuyor",
            ));
        }
        let texels = if up {
            flip(&texels, width as usize)
        } else {
            texels
        };
        let map = EnvironmentMap::new(width, height, texels);
        Ok(self.scene.add_environment(map).0)
    }
    pub fn set_background(&mut self, r: f32, g: f32, b: f32) {
        self.scene.background = Vec3::new(r, g, b);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn set_backdrop(
        &mut self,
        map: i32,
        intensity: f32,
        x: f32,
        y: f32,
        z: f32,
        w: f32,
        blurriness: f32,
    ) {
        self.scene.backdrop = (map >= 0).then(|| Backdrop {
            map: EnvironmentId(map as u32),
            intensity,
            rotation: Quat::from_xyzw(x, y, z, w),
            blurriness,
        });
    }
    pub fn set_environment(&mut self, map: i32, intensity: f32, x: f32, y: f32, z: f32, w: f32) {
        self.scene.environment = (map >= 0).then(|| Environment {
            map: EnvironmentId(map as u32),
            intensity,
            rotation: Quat::from_xyzw(x, y, z, w),
        });
    }

    /// Dünya matrisleri; yalnız deneme için.
    pub fn world(&mut self, id: u32) -> Result<Vec<f32>, JsError> {
        self.scene.update();
        let id = self.node(id)?;
        Ok(self.scene.world(id).to_cols_array().to_vec())
    }
    /// Düğüm, geometri, malzeme, doku sayısı ve görünen mesh sayısı; yalnız deneme için.
    pub fn counts(&mut self) -> Vec<u32> {
        self.scene.update();
        let s = &self.scene;
        let live = s.geometries().iter().filter(|g| !g.indices.is_empty());
        let shown = s
            .mesh_refs()
            .iter()
            .filter(|m| m.geometry != NONE && m.visible != 0);
        [
            s.len(),
            live.count(),
            s.materials().len(),
            s.textures().iter().filter(|t| t.rgba.len() > 4).count(),
            shown.count(),
        ]
        .map(|v| v as u32)
        .to_vec()
    }
}

#[wasm_bindgen]
pub struct NativeRenderer {
    gpu: Gpu,
    stats: FrameStats,
}

#[wasm_bindgen]
impl NativeRenderer {
    pub async fn create(canvas: web_sys::HtmlCanvasElement) -> Result<NativeRenderer, JsError> {
        Ok(Self {
            gpu: Gpu::new(canvas).await?,
            stats: FrameStats::default(),
        })
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        self.gpu.resize(width, height);
    }
    /// `camera`: dikey açı (derece), en-boy, yakın, uzak, sonra dünya matrisinin sütunları (16).
    pub fn render(
        &mut self,
        scene: &mut NativeScene,
        camera: &[f32],
        tone: u32,
        exposure: f32,
    ) -> Result<(), JsError> {
        self.gpu.renderer.tone_mapping =
            ToneMapping::from_three(tone).ok_or_else(|| JsError::new("bilinmeyen toneMapping"))?;
        self.gpu.renderer.exposure = exposure;
        let column = |i: usize| Vec3::from_slice(&camera[4 + i * 4..]);
        let position = column(3);
        // Hedefi uzağa koy: uzak konumda birim vektör eklemek yönü yuvarlar.
        let reach = 1.0 + position.length();
        let camera = PerspectiveCamera {
            position,
            target: position - column(2).normalize_or(Vec3::Z) * reach,
            up: column(1).normalize_or(Vec3::Y),
            ..PerspectiveCamera::new(camera[0], camera[1], camera[2], camera[3])
        };
        scene.scene.update();
        self.stats = self.gpu.draw(&scene.scene, &camera)?;
        Ok(())
    }
    #[wasm_bindgen(getter)]
    pub fn draws(&self) -> u32 {
        self.stats.draw_calls
    }
    #[wasm_bindgen(getter)]
    pub fn shadow_draws(&self) -> u32 {
        self.stats.shadow_draws
    }
    #[wasm_bindgen(getter)]
    pub fn uploaded(&self) -> f64 {
        self.stats.uploaded_bytes as f64
    }
    pub async fn visible(&self) -> u32 {
        self.gpu.renderer.read_visible_count().await
    }
}

fn gltf(e: rustgen_gltf::Error) -> JsError {
    JsError::new(&format!("{e:?}"))
}

/// Okunmuş glTF. JS bundan kendi nesnelerini kurar.
#[wasm_bindgen]
pub struct GltfAsset {
    scene: Scene,
    loaded: rustgen_gltf::Loaded,
    nodes: Vec<NodeId>,
}

#[wasm_bindgen]
impl GltfAsset {
    /// `names` ve `files`: dosyanın başvurduğu dış kaynaklar, aynı sırada.
    pub fn parse(
        bytes: Vec<u8>,
        names: Vec<String>,
        files: Vec<js_sys::Uint8Array>,
    ) -> Result<GltfAsset, JsError> {
        let document = rustgen_gltf::Document::parse(&bytes, &mut |name| {
            let i = names.iter().position(|n| n == name)?;
            Some(files[i].to_vec())
        })
        .map_err(gltf)?;
        drop(bytes);
        let images = document
            .images()
            .iter()
            .map(rustgen_gltf::decode)
            .collect::<Result<_, _>>()
            .map_err(gltf)?;
        let mut scene = Scene::new();
        let loaded = document.instantiate(&mut scene, images).map_err(gltf)?;
        let nodes = scene.nodes().collect();
        Ok(Self {
            scene,
            loaded,
            nodes,
        })
    }

    /// Düğüm başına 14 sözcük: ebeveynin sırası, geometri, malzeme, glTF düğümü, konum, dönüş, ölçek. Ebeveyn önce gelir; ilki köktür.
    pub fn nodes(&self) -> Vec<u32> {
        let mut slot = vec![NONE; self.nodes.len()];
        let mut source = vec![NONE; self.nodes.len()];
        for (i, id) in self.nodes.iter().enumerate() {
            slot[id.index() as usize] = i as u32;
        }
        for (i, id) in self.loaded.nodes.iter().enumerate() {
            if let Some(id) = id {
                source[slot[id.index() as usize] as usize] = i as u32;
            }
        }
        let mut out = Vec::with_capacity(self.nodes.len() * 14);
        for (i, (&id, mesh)) in self.nodes.iter().zip(self.scene.mesh_refs()).enumerate() {
            let parent = self.scene.parent(id);
            out.extend([
                parent.map_or(NONE, |p| slot[p.index() as usize]),
                mesh.geometry,
                mesh.material,
                source[i],
            ]);
            let t = self.scene.transform(id);
            let values = [t.position.to_array(), t.scale.to_array()];
            out.extend(t.rotation.to_array().map(f32::to_bits));
            out.extend(values.as_flattened().iter().map(|v| v.to_bits()));
        }
        out
    }
    pub fn node_name(&self, gltf_node: usize) -> Option<String> {
        self.loaded.node_names[gltf_node].clone()
    }
    pub fn geometry_count(&self) -> usize {
        self.scene.geometries().len()
    }
    pub fn geometry(&self, i: usize) -> NativeGeometry {
        NativeGeometry(self.scene.geometries()[i].clone())
    }
    pub fn material_count(&self) -> usize {
        self.scene.materials().len()
    }
    pub fn material(&self, i: usize) -> Vec<u32> {
        material_words(&self.scene.materials()[i])
    }
    pub fn material_name(&self, i: usize) -> Option<String> {
        self.loaded.material_names[i].clone()
    }
    pub fn texture_count(&self) -> usize {
        self.scene.textures().len()
    }
    pub fn image(&self, i: usize) -> NativeImage {
        let t = &self.scene.textures()[i];
        NativeImage {
            width: t.width,
            height: t.height,
            rgba: t.rgba.clone(),
        }
    }
    /// `bridge.js` içindeki `format()` ile aynı bitler.
    pub fn format(&self, i: usize) -> u32 {
        let t = &self.scene.textures()[i];
        let wrap = |w| match w {
            Wrap::Repeat => 0,
            Wrap::Clamp => 1,
            Wrap::Mirror => 2,
        };
        let linear = |f| u32::from(f == Filter::Linear);
        wrap(t.sampler.wrap_u)
            | wrap(t.sampler.wrap_v) << 2
            | linear(t.sampler.mag) << 4
            | linear(t.sampler.min) << 5
            | t.sampler.mip.map_or(0, |m| 64 | linear(m) << 7)
            | u32::from(t.srgb) << 8
    }
    /// Işık başına: glTF düğümü, tür (1 yön, 2 nokta), renk (3), şiddet, menzil.
    pub fn lights(&self) -> Vec<f32> {
        let mut out = Vec::new();
        for (&node, light) in self.loaded.light_nodes.iter().zip(&self.scene.lights) {
            let (kind, color, intensity, distance) = match *light {
                Light::Ambient { .. } => continue,
                Light::Directional {
                    color, intensity, ..
                } => (1.0, color, intensity, 0.0),
                Light::Point {
                    color,
                    intensity,
                    distance,
                    ..
                } => (2.0, color, intensity, distance),
            };
            out.extend([
                node as f32,
                kind,
                color.x,
                color.y,
                color.z,
                intensity,
                distance,
            ]);
        }
        out
    }
    /// Kamera başına: glTF düğümü, dikey açı, en-boy, yakın, uzak.
    pub fn cameras(&self) -> Vec<f32> {
        let nodes = self.loaded.camera_nodes.iter();
        nodes
            .zip(&self.loaded.cameras)
            .flat_map(|(&n, c)| [n as f32, c.fov_y, c.aspect, c.near, c.far])
            .collect()
    }
    pub fn warnings(&self) -> Vec<String> {
        self.loaded.warnings.clone()
    }
}
