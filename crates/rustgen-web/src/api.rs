//! `js/src/bridge.js`'in karşı ucu. Kayıtlar ortak ara bellekte 32 bitlik sözcükler olarak gelir; düzenleri iki tarafta aynı sabitlerle yazılıdır.
use crate::{Gpu, err};
use rustgen_core::{
    Alpha, Backdrop, Environment, EnvironmentId, EnvironmentMap, Filter, Geometry, GeometryId,
    Light, Map, Material, MaterialId, MorphTarget, NONE, NodeId, PerspectiveCamera, Sampler, Scene,
    Shading, Shadow, Side, Skin, SkinId, Texture, TextureId, ToneMapping, Transform, Vertex,
    VertexExt, VertexSkin, Wrap,
    animation::{ActionId, Animation, Channel, Clip, Interpolation, Layer, Mixer, Source, Track},
    environment::half,
    glam::{Affine3A, Mat4, Quat, Vec3, Vec4},
    trig::sin_cos,
};
use rustgen_render::FrameStats;
use std::{cell::Cell, sync::Arc};
use wasm_bindgen::prelude::*;

const ADD: usize = 15;
const MOVE: usize = 11;
const MATERIAL: usize = 56;
const LIGHT: usize = 22;
const LAYER: usize = 8;
/// Ebeveyn aynı partideki bir düğümdür; kalan bitler sırası.
const BATCH: u32 = 1 << 31;

thread_local! {
    static STAGE: Cell<Vec<u32>> = const { Cell::new(Vec::new()) };
    /// Tek düğümün okunan değerleri. `STAGE` doldurulurken de okunabilsin diye ayrıdır.
    static VALUES: Cell<[[f32; 4]; 3]> = const { Cell::new([[0.0; 4]; 3]) };
}
/// JS ile ortak ara bellek. Çağrı süresince alınır, bitince yerine konur; adresi değişmez.
struct Stage(Vec<u32>);
impl Stage {
    fn take() -> Self {
        Self(STAGE.take())
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        STAGE.set(std::mem::take(&mut self.0));
    }
}
impl std::ops::Deref for Stage {
    type Target = Vec<u32>;
    fn deref(&self) -> &Vec<u32> {
        &self.0
    }
}
impl std::ops::DerefMut for Stage {
    fn deref_mut(&mut self) -> &mut Vec<u32> {
        &mut self.0
    }
}

/// Ara belleğin adresi; en az `words` sözcük. İçindekiler korunur.
#[wasm_bindgen]
pub fn reserve(words: usize) -> usize {
    let mut stage = Stage::take();
    if stage.len() < words {
        stage.resize(words, 0);
    }
    stage.as_ptr() as usize
}

/// `NativeMixer::read`'in yazdığı 12 sayının adresi; hiç değişmez.
#[wasm_bindgen]
pub fn values_address() -> usize {
    VALUES.with(Cell::as_ptr) as usize
}

fn vec3(w: &[u32]) -> Vec3 {
    Vec3::new(
        f32::from_bits(w[0]),
        f32::from_bits(w[1]),
        f32::from_bits(w[2]),
    )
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
    pub fn skinned(&self) -> bool {
        !self.0.skin.is_empty()
    }
    pub fn joints(&self) -> Vec<u16> {
        self.0.skin.iter().flat_map(|v| v.joints).collect()
    }
    pub fn weights(&self) -> Vec<f32> {
        self.0.skin.iter().flat_map(|v| v.weights).collect()
    }
    pub fn index(&self) -> Vec<u32> {
        self.0.indices.clone()
    }
    pub fn morph_count(&self) -> usize {
        self.0.morph.as_ref().map_or(0, |m| m.targets())
    }
    /// Köşe başına kayma; hedef o niteliği oynatmıyorsa boş. `attribute`: 0 konum, 1 normal.
    pub fn morph_target(&self, target: usize, attribute: u32) -> Vec<f32> {
        let t = self.0.morph.as_ref().unwrap().target(target);
        let values = if attribute == 0 { t.position } else { t.normal };
        values.into_flattened()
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
}

impl NativeScene {
    fn node(&self, id: u32) -> Result<NodeId, JsError> {
        self.nodes
            .get(id as usize)
            .copied()
            .flatten()
            .ok_or_else(|| JsError::new("invalid node"))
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

    /// Kayıt: ebeveyn, geometri, malzeme, bayraklar, dönüş türü, konum, dönüş, ölçek. Yeni numaraları başa yazar.
    pub fn add(&mut self, count: usize) -> Result<(), JsError> {
        let mut stage = Stage::take();
        for i in 0..count {
            let w: [u32; ADD] = stage[i * ADD..][..ADD].try_into().unwrap();
            let parent = match w[0] {
                NONE => None,
                // Daha önceki kayıtların numarası, okunmuş alanın üstüne yazılmıştır.
                p if p & BATCH != 0 => Some(self.node(stage[(p & !BATCH) as usize])?),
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
            stage[i] = index;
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
        let mut stage = Stage::take();
        let ids = stage[..count]
            .iter()
            .map(|&id| self.node(id))
            .collect::<Result<Vec<_>, _>>()?;
        stage.clear();
        let nodes = &mut self.nodes;
        self.scene
            .remove_many(&ids, |id| {
                nodes[id.index() as usize] = None;
                stage.push(id.index());
            })
            .map_err(|e| JsError::new(&format!("{e:?}")))
    }

    pub fn set_parents(&mut self, count: usize) -> Result<(), JsError> {
        let stage = Stage::take();
        let moves = stage[..count * 2]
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
        let stage = Stage::take();
        for i in 0..count {
            let [id, g, m] = stage[i * 3..][..3].try_into().unwrap();
            let id = self.node(id)?;
            self.scene
                .set_mesh(id, GeometryId(g), MaterialId(m))
                .map_err(|e| JsError::new(&format!("{e:?}")))?;
        }
        Ok(())
    }

    pub fn set_flags(&mut self, count: usize) -> Result<(), JsError> {
        let stage = Stage::take();
        for i in 0..count {
            let [id, flags] = stage[i * 2..][..2].try_into().unwrap();
            let id = self.node(id)?;
            self.flags(id, flags)?;
        }
        Ok(())
    }

    pub fn set_transforms(&mut self, count: usize) -> Result<(), JsError> {
        let stage = Stage::take();
        for w in stage[..count * MOVE].as_chunks::<MOVE>().0.iter() {
            let id = self.node(w[0] & 0x0fff_ffff)?;
            *self.scene.transform_mut(id) = transform(w[0] >> 28, &w[1..]);
        }
        Ok(())
    }

    pub fn set_materials(&mut self, count: usize) {
        let stage = Stage::take();
        // Yeni numaralar sırayla verilir ama kirli listesi onları karışık getirebilir.
        for w in stage[..count * MATERIAL].as_chunks::<MATERIAL>().0.iter() {
            while self.scene.materials().len() <= w[0] as usize {
                self.scene.add_material(Material::standard(Vec3::ONE));
            }
            *self.scene.material_mut(MaterialId(w[0])) = material(w);
        }
    }

    pub fn set_lights(&mut self, count: usize) {
        let stage = Stage::take();
        self.scene.lights.clear();
        self.scene.lights.extend(
            stage[..count * LIGHT]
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
        joints: Option<Vec<f32>>,
        weights: Option<Vec<f32>>,
        index: Option<Vec<u32>>,
        morph: Vec<js_sys::Float32Array>,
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
            (&joints, 4),
            (&weights, 4),
        ]
        .iter()
        .any(|&(v, size)| short(v, size))
        {
            return Err(JsError::new("geometry attributes differ in length"));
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
            return Err(JsError::new("index exceeds the vertex count"));
        }
        let joint = |j: &f32| (0.0..=65535.0).contains(j);
        if joints.as_ref().is_some_and(|v| !v.iter().all(joint)) {
            return Err(JsError::new("bone index must be between 0 and 65535"));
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
        if joints.is_some() && weights.is_some() {
            geometry.skin = (0..count as usize)
                .map(|i| VertexSkin {
                    joints: at(&joints, i, [0.0; 4]).map(|j| j as u16),
                    weights: at(&weights, i, [0.0; 4]),
                })
                .collect();
        }
        // Hedef başına konum, normal ve renk kaymaları; oynamayan nitelik boş dizidir.
        let targets = morph.as_chunks::<3>().0.iter().map(|[p, n, c]| {
            let xyz = |a: &js_sys::Float32Array| a.to_vec().as_chunks::<3>().0.to_vec();
            MorphTarget {
                position: xyz(p),
                normal: xyz(n),
                color: c.to_vec().as_chunks::<4>().0.to_vec(),
            }
        });
        let targets: Vec<_> = targets.collect();
        let fits = |n: usize| n == 0 || n == count as usize;
        if !targets
            .iter()
            .all(|t| fits(t.position.len()) && fits(t.normal.len()) && fits(t.color.len()))
        {
            return Err(JsError::new("morph targets differ in length"));
        }
        geometry.set_morph(&targets);
        self.put_geometry(id, Arc::new(geometry));
        Ok(())
    }
    /// Kayıt: düğüm, ağırlık sayısı, ağırlıklar. `words`: kayıtların toplam uzunluğu.
    pub fn set_weights(&mut self, words: usize) -> Result<(), JsError> {
        let stage = Stage::take();
        let mut rest = &stage[..words];
        while let [id, count, tail @ ..] = rest {
            let Some((values, next)) = tail.split_at_checked(*count as usize) else {
                return Err(JsError::new("broken weight record"));
            };
            self.scene
                .set_morph_weights(self.node(*id)?, 0, bytemuck::cast_slice(values))
                .map_err(|e| JsError::new(&format!("{e:?}")))?;
            rest = next;
        }
        Ok(())
    }
    /// `joints`: düğüm numaraları, `NONE` boş kemik. `inverse`: kemik başına 16 sayı, sütun öncelikli.
    pub fn set_skin(&mut self, id: u32, joints: &[u32], inverse: &[f32]) {
        let skin = Skin {
            joints: joints.iter().map(|&j| self.node(j).ok()).collect(),
            inverse_bind: inverse.as_chunks::<16>().0.iter().map(affine).collect(),
        };
        while self.scene.skins().len() <= id as usize {
            self.scene.add_skin(Skin {
                joints: Vec::new(),
                inverse_bind: Vec::new(),
            });
        }
        self.scene.set_skin(SkinId(id), skin);
    }
    pub fn set_mesh_skin(&mut self, id: u32, skin: u32) -> Result<(), JsError> {
        let id = self.node(id)?;
        self.scene
            .set_mesh_skin(id, (skin != NONE).then_some(SkinId(skin)))
            .map_err(|e| JsError::new(&format!("{e:?}")))
    }
    /// Karıştırıcının `since` numaralı hesaptan sonra değişen değerlerini yazar. `nodes`: hedef başına düğüm numarası ya da `NONE`.
    pub fn apply_mixer(&mut self, mixer: &NativeMixer, nodes: &[u32], since: u32) {
        let known = &self.nodes;
        mixer.mixer.apply(&mut self.scene, since, |target| {
            *known.get(*nodes.get(target as usize)? as usize)?
        });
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
            return Err(JsError::new("the texture's size does not match its data"));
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
                "the environment map's size does not match its data",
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

    /// Morph ağırlıkları; yalnız deneme için.
    pub fn weights(&self, id: u32) -> Result<Vec<f32>, JsError> {
        Ok(self.scene.morph_weights(self.node(id)?).to_vec())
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

fn affine(m: &[f32; 16]) -> Affine3A {
    Affine3A::from_mat4(Mat4::from_cols_array(m))
}

const CHANNELS: [Channel; 4] = [
    Channel::Position,
    Channel::Rotation,
    Channel::Scale,
    Channel::Weights(0),
];
const INTERPOLATIONS: [Interpolation; 3] = [
    Interpolation::Step,
    Interpolation::Linear,
    Interpolation::CubicSpline,
];

/// Derlenmiş klip; onu oynatan bütün karıştırıcılar paylaşır.
#[wasm_bindgen]
pub struct NativeClip(Arc<Clip>);

#[wasm_bindgen]
impl NativeClip {
    /// Kanal başına `channels`: `CHANNELS`, `interpolations`: `INTERPOLATIONS` sırası.
    #[wasm_bindgen(constructor)]
    pub fn new(
        channels: &[u32],
        interpolations: &[u32],
        times: Vec<js_sys::Float32Array>,
        values: Vec<js_sys::Float32Array>,
    ) -> Result<NativeClip, JsError> {
        // Ortak zaman dizisi JS'te de aynı nesnedir.
        let mut shared: Vec<(js_sys::Float32Array, Arc<[f32]>)> = Vec::new();
        let mut tracks = Vec::with_capacity(channels.len());
        for (i, (&c, &k)) in channels.iter().zip(interpolations).enumerate() {
            let known = shared
                .iter()
                .rev()
                .take(4)
                .find(|(a, _)| js_sys::Object::is(a, &times[i]));
            let time = known.map(|(_, t)| t.clone()).unwrap_or_else(|| {
                let t: Arc<[f32]> = times[i].to_vec().into();
                shared.push((times[i].clone(), t.clone()));
                t
            });
            tracks.push(Track {
                target: i as u32,
                channel: CHANNELS[c as usize],
                interpolation: INTERPOLATIONS[k as usize],
                times: time,
                values: values[i].to_vec().into(),
            });
        }
        let clip = Clip::new(&tracks).map_err(|e| JsError::new(&format!("clip: {e:?}")))?;
        Ok(Self(Arc::new(clip)))
    }
}

/// `js/src/animation.js`'teki `AnimationMixer`'ın hesap kısmı.
#[wasm_bindgen]
#[derive(Default)]
pub struct NativeMixer {
    mixer: Mixer,
    /// Hedef başına konum, dönüş ve ölçek bağı ya da `NONE`
    targets: Vec<[u32; 3]>,
    /// Hedef ve dörderli ağırlık bağları
    weights: Vec<(u32, Vec<u32>)>,
}

#[wasm_bindgen]
impl NativeMixer {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn bind(&mut self, target: usize, channel: usize) -> u32 {
        if self.targets.len() <= target {
            self.targets.resize(target + 1, [NONE; 3]);
        }
        let binding = self.mixer.bind(target as u32, CHANNELS[channel]);
        self.targets[target][channel] = binding;
        binding
    }
    /// Hedefin bütün ağırlıkları için `groups` tane dörtlü bağ; sıraları ardışıktır, ilkini döndürür.
    pub fn bind_weights(&mut self, target: u32, groups: u32) -> u32 {
        // `apply_mixer` yazmaz: değerler JS'teki diziden geçer.
        let bind = |k| self.mixer.bind(NONE, Channel::Weights(k));
        let bindings: Vec<_> = (0..groups).map(bind).collect();
        let first = bindings[0];
        self.weights.push((target, bindings));
        first
    }
    /// `since` numaralı hesaptan sonra ağırlığı değişen hedefleri ara belleğe yazar: hedef, dörtlü sayısı, ağırlıklar.
    /// Bir ağırlık değişince three.js'teki gibi hepsi yazılır. Toplam sözcük sayısını döndürür.
    pub fn read_weights(&self, since: u32) -> usize {
        let mut stage = Stage::take();
        let mut n = 0;
        for (target, bindings) in &self.weights {
            if !bindings.iter().any(|&b| self.mixer.changed(b, since)) {
                continue;
            }
            let values = bindings.iter().map(|&b| self.mixer.value(b).to_array());
            let values = values.flatten().map(f32::to_bits);
            let end = n + 2 + bindings.len() * 4;
            if stage.len() < end {
                stage.resize(end, 0);
            }
            let record = [*target, bindings.len() as u32].into_iter().chain(values);
            stage[n..end]
                .iter_mut()
                .zip(record)
                .for_each(|(w, v)| *w = v);
            n = end;
        }
        n
    }
    /// Kayıt: bağ, özgün değer (4). Bağlar hesaba girmeye başlar.
    pub fn start(&mut self, count: usize) {
        for w in Stage::take()[..count * 5].as_chunks::<5>().0 {
            let v = [w[1], w[2], w[3], w[4]].map(f32::from_bits);
            self.mixer.set_live(w[0], Some(Vec4::from_array(v)));
        }
    }
    /// Bağı hesaptan çıkarır.
    pub fn stop(&mut self, binding: u32) {
        self.mixer.set_live(binding, None);
    }
    pub fn add_action(&mut self, clip: &NativeClip, bindings: Vec<u32>) -> u32 {
        self.mixer.add_action(clip.0.clone(), bindings).0
    }
    pub fn remove_action(&mut self, id: u32) {
        self.mixer.remove_action(ActionId(id));
    }
    /// Kayıt: eylem ya da `NONE`, ek mi, ağırlık; eylemde klip anı iki f32'nin toplamı, değilse bağ ve değeri (4). Hesabın numarasını döndürür.
    pub fn evaluate(&mut self, count: usize) -> u32 {
        let stage = Stage::take();
        let layers = stage[..count * LAYER].as_chunks::<LAYER>().0.iter();
        let layers = layers.map(|w| {
            let f = |i: usize| f32::from_bits(w[i]);
            Layer {
                source: if w[0] == NONE {
                    Source::Value(w[3], Vec4::new(f(4), f(5), f(6), f(7)))
                } else {
                    Source::Clip(ActionId(w[0]), f64::from(f(3)) + f64::from(f(4)))
                },
                weight: f(2),
                additive: w[1] != 0,
            }
        });
        self.mixer.evaluate(&layers.collect::<Vec<_>>());
        self.mixer.epoch()
    }
    /// Hedefin değerlerini `values_address`'e yazar: konum, dönüş, ölçek (4'er sayı). `since`'ten sonra değişenlerin bitlerini döndürür.
    pub fn read(&self, target: usize, since: u32) -> u32 {
        let mut mask = 0;
        let mut values = [[0.0; 4]; 3];
        for (i, &binding) in self.targets[target].iter().enumerate() {
            if binding != NONE && self.mixer.changed(binding, since) {
                values[i] = self.mixer.value(binding).to_array();
                mask |= 1 << i;
            }
        }
        VALUES.set(values);
        mask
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
            ToneMapping::from_three(tone).ok_or_else(|| JsError::new("unknown toneMapping"))?;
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
    animations: Vec<Animation>,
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
            animations: document.animations().to_vec(),
            loaded,
            nodes,
        })
    }

    /// Düğüm başına 15 sözcük: ebeveynin sırası, geometri, malzeme, glTF düğümü, iskelet, dönüş, konum, ölçek. Ebeveyn önce gelir; ilki köktür.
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
        let mut out = Vec::with_capacity(self.nodes.len() * 15);
        for (i, (&id, mesh)) in self.nodes.iter().zip(self.scene.mesh_refs()).enumerate() {
            let parent = self.scene.parent(id);
            out.extend([
                parent.map_or(NONE, |p| slot[p.index() as usize]),
                mesh.geometry,
                mesh.material,
                source[i],
                self.scene.mesh_skin(id).map_or(NONE, |s| s.0),
            ]);
            let t = self.scene.transform(id);
            let values = [t.position.to_array(), t.scale.to_array()];
            out.extend(t.rotation.to_array().map(f32::to_bits));
            out.extend(values.as_flattened().iter().map(|v| v.to_bits()));
        }
        out
    }
    pub fn skin_count(&self) -> usize {
        self.scene.skins().len()
    }
    /// Kemiklerin glTF düğüm numaraları; etkin sahnede olmayan `NONE`.
    pub fn joints(&self, skin: usize) -> Vec<u32> {
        let nodes = self.loaded.nodes.iter().enumerate();
        let source: std::collections::HashMap<_, _> = nodes
            .filter_map(|(i, id)| Some((id.as_ref()?, i as u32)))
            .collect();
        let joints = self.scene.skins()[skin].joints.iter();
        let find = |id: &Option<NodeId>| source.get(id.as_ref()?).copied();
        joints.map(|id| find(id).unwrap_or(NONE)).collect()
    }
    /// Kemik başına 16 sayı, sütun öncelikli.
    pub fn inverse_bind(&self, skin: usize) -> Vec<f32> {
        let m = self.scene.skins()[skin].inverse_bind.iter();
        m.flat_map(|&m| Mat4::from(m).to_cols_array()).collect()
    }
    pub fn animation_count(&self) -> usize {
        self.animations.len()
    }
    pub fn animation_name(&self, i: usize) -> Option<String> {
        self.animations[i].name.clone()
    }
    /// Kanal başına: glTF düğümü, özellik, ara değer türü, aynı zaman dizisini ilk kullanan kanal.
    pub fn animation_tracks(&self, i: usize) -> Vec<u32> {
        let tracks = &self.animations[i].tracks;
        let mut out = Vec::with_capacity(tracks.len() * 4);
        let mut first = std::collections::HashMap::new();
        for (i, t) in tracks.iter().enumerate() {
            let owner = *first.entry(t.times.as_ptr()).or_insert(i as u32);
            let channel = CHANNELS.iter().position(|c| *c == t.channel).unwrap() as u32;
            out.extend([t.target, channel, t.interpolation as u32, owner]);
        }
        out
    }
    pub fn track_times(&self, animation: usize, track: usize) -> Vec<f32> {
        self.animations[animation].tracks[track].times.to_vec()
    }
    pub fn track_values(&self, animation: usize, track: usize) -> Vec<f32> {
        self.animations[animation].tracks[track].values.to_vec()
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
