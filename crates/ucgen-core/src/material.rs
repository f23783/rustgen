use crate::Map;
use glam::Vec3;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shading {
    Basic,
    Standard,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Front,
    Double,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alpha {
    Opaque,
    /// Alfa bu eşiğin altındaysa piksel atılır.
    Mask(f32),
    /// Arkadan öne sıralanır, derinliğe yazmaz (three.js `GLTFLoader` BLEND ile aynı).
    Blend,
}

/// Renkler doğrusal uzaydadır; `hex` sRGB'den çevirir (three.js `Color(0x...)` ile aynı).
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub shading: Shading,
    pub side: Side,
    pub color: Vec3,
    pub emissive: Vec3,
    pub roughness: f32,
    pub metalness: f32,
    pub opacity: f32,
    pub alpha: Alpha,
    /// rgb × `color`, a × `opacity`
    pub color_map: Option<Map>,
    /// G: pürüz, B: metallik
    pub metal_rough_map: Option<Map>,
    pub normal_map: Option<Map>,
    pub normal_scale: [f32; 2],
    /// R: örtme, yalnız dolaylı ışığa uygulanır
    pub occlusion_map: Option<Map>,
    pub occlusion_strength: f32,
    pub emissive_map: Option<Map>,
    /// `VertexExt::color` ile çarp
    pub vertex_colors: bool,
    pub flat_shading: bool,
}
impl Material {
    /// three.js varsayılanları: roughness 1, metalness 0, FrontSide.
    pub fn standard(color: Vec3) -> Self {
        Self {
            shading: Shading::Standard,
            side: Side::Front,
            color,
            emissive: Vec3::ZERO,
            roughness: 1.0,
            metalness: 0.0,
            opacity: 1.0,
            alpha: Alpha::Opaque,
            color_map: None,
            metal_rough_map: None,
            normal_map: None,
            normal_scale: [1.0; 2],
            occlusion_map: None,
            occlusion_strength: 1.0,
            emissive_map: None,
            vertex_colors: false,
            flat_shading: false,
        }
    }
    pub fn basic(color: Vec3) -> Self {
        Self {
            shading: Shading::Basic,
            ..Self::standard(color)
        }
    }
}
impl Material {
    /// Renk, pürüz-metal, normal, örtme, ışıma sırasıyla.
    pub fn maps(&self) -> [Option<Map>; 5] {
        [
            self.color_map,
            self.metal_rough_map,
            self.normal_map,
            self.occlusion_map,
            self.emissive_map,
        ]
    }
}
pub fn hex(rgb: u32) -> Vec3 {
    fn linear(byte: u32) -> f32 {
        let c = f64::from(byte & 255) / 255.0;
        let value = if c < 0.04045 {
            c * 0.0773993808
        } else {
            (c * 0.9478672986 + 0.0521327014).powf(2.4)
        };
        value as f32
    }
    Vec3::new(linear(rgb >> 16), linear(rgb >> 8), linear(rgb))
}
