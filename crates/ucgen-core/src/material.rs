use glam::Vec3;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shading { Basic, Standard }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side { Front, Double }

/// Renkler doğrusal uzaydadır; `hex` sRGB'den çevirir (three.js `Color(0x...)` ile aynı).
#[derive(Clone, Debug, PartialEq)]
pub struct Material { pub shading: Shading, pub side: Side, pub color: Vec3, pub emissive: Vec3, pub roughness: f32, pub metalness: f32 }
impl Material {
    /// three.js varsayılanları: roughness 1, metalness 0, FrontSide.
    pub fn standard(color: Vec3) -> Self { todo!() }
    pub fn basic(color: Vec3) -> Self { todo!() }
}
pub fn hex(rgb: u32) -> Vec3 { todo!() }
