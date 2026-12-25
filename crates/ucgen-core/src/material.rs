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

/// Renkler doğrusal uzaydadır; `hex` sRGB'den çevirir (three.js `Color(0x...)` ile aynı).
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub shading: Shading,
    pub side: Side,
    pub color: Vec3,
    pub emissive: Vec3,
    pub roughness: f32,
    pub metalness: f32,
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
        }
    }
    pub fn basic(color: Vec3) -> Self {
        Self {
            shading: Shading::Basic,
            ..Self::standard(color)
        }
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
