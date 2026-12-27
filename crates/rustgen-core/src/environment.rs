//! Ortam haritası: metallerin yansıttığı çevre ve sahnenin gökyüzü ışığı.
use glam::{Quat, Vec3};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EnvironmentId(pub u32);

/// Eşdikdörtgen (enlem-boylam) görüntü. Doğrusal renk, RGBA yarım kesinlik (f16 bitleri).
/// Satırlar yukarıdan aşağı: ilk satır +Y yönüdür (`.hdr` dosyasındaki sıra).
#[derive(Clone, Debug)]
pub struct EnvironmentMap {
    pub width: u32,
    pub height: u32,
    pub texels: Arc<[[u16; 4]]>,
}

impl EnvironmentMap {
    /// Panik: boyut sıfırsa ya da uzunluk tutmuyorsa.
    pub fn new(width: u32, height: u32, texels: impl Into<Arc<[[u16; 4]]>>) -> Self {
        let texels = texels.into();
        assert!(width > 0 && height > 0, "empty environment map");
        assert_eq!(
            texels.len(),
            width as usize * height as usize,
            "environment map length"
        );
        Self {
            width,
            height,
            texels,
        }
    }

    /// `f(yön)`: birim yön için doğrusal renk. Yön, three.js `equirectDirection` ile aynıdır.
    pub fn from_fn(width: u32, height: u32, f: impl Fn(Vec3) -> Vec3) -> Self {
        use std::f32::consts::{PI, TAU};
        let mut texels = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height {
            let latitude = (0.5 - (y as f32 + 0.5) / height as f32) * PI;
            for x in 0..width {
                let longitude = ((x as f32 + 0.5) / width as f32 - 0.5) * TAU;
                let (s, c) = longitude.sin_cos();
                let color = f(Vec3::new(
                    latitude.cos() * c,
                    latitude.sin(),
                    latitude.cos() * s,
                ));
                texels.push([half(color.x), half(color.y), half(color.z), half(1.0)]);
            }
        }
        Self::new(width, height, texels)
    }
}

impl EnvironmentMap {
    /// Kenarları `k` kat küçültür; her piksel kendi `k`×`k` bloğunun ortalamasıdır. O(piksel).
    pub fn shrink(&self, k: u32) -> Self {
        assert!(k > 0, "zero factor");
        let (w, h) = (self.width.div_ceil(k), self.height.div_ceil(k));
        let mut texels = Vec::with_capacity(w as usize * h as usize);
        let mut sums = vec![([0f32; 4], 0f32); w as usize];
        for rows in self.texels.chunks(self.width as usize * k as usize) {
            sums.fill(([0.0; 4], 0.0));
            for row in rows.chunks(self.width as usize) {
                for (block, (sum, n)) in row.chunks(k as usize).zip(&mut sums) {
                    for texel in block {
                        for (sum, &v) in sum.iter_mut().zip(texel) {
                            *sum += unhalf(v);
                        }
                    }
                    *n += block.len() as f32;
                }
            }
            texels.extend(sums.iter().map(|(sum, n)| sum.map(|v| half(v / n))));
        }
        Self::new(w, h, texels)
    }
}

/// f16 bitlerinden f32; tam karşılığı vardır.
pub fn unhalf(h: u16) -> f32 {
    let (exponent, mantissa) = (u32::from(h >> 10 & 31), u32::from(h & 0x3ff));
    let v = match exponent {
        0 => mantissa as f32 * 2f32.powi(-24),
        31 => f32::from_bits(0x7f80_0000 | mantissa << 13),
        _ => f32::from_bits((exponent + 112) << 23 | mantissa << 13),
    };
    if h & 0x8000 == 0 { v } else { -v }
}

/// three.js `DataUtils.toHalfFloat`: ±65504'e kenetler, sıfıra doğru yuvarlar. NaN sıfır olur.
pub fn half(v: f32) -> u16 {
    if v.is_nan() {
        return 0;
    }
    let bits = v.clamp(-65504.0, 65504.0).to_bits();
    let sign = (bits >> 16) as u16 & 0x8000;
    let exponent = (bits >> 23 & 0xff) as i32 - 127;
    let mantissa = bits & 0x7f_ffff;
    let magnitude = match exponent {
        ..-24 => 0,
        // Alt normal: gizli bir de kaydırılır.
        -24..-14 => (mantissa | 0x80_0000) >> (-exponent - 1),
        _ => ((exponent + 15) as u32) << 10 | mantissa >> 13,
    };
    sign | magnitude as u16
}

/// `Scene::environment`: bütün `Standard` malzemeleri aydınlatır (three.js `scene.environment`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment {
    pub map: EnvironmentId,
    pub intensity: f32,
    pub rotation: Quat,
}

/// `Scene::backdrop`: haritayı arka plan olarak çizer (three.js `scene.background` = doku).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backdrop {
    pub map: EnvironmentId,
    pub intensity: f32,
    pub rotation: Quat,
    /// 0 net, 1 en bulanık.
    pub blurriness: f32,
}

impl Environment {
    pub fn new(map: EnvironmentId) -> Self {
        Self {
            map,
            intensity: 1.0,
            rotation: Quat::IDENTITY,
        }
    }
}
impl Backdrop {
    pub fn new(map: EnvironmentId) -> Self {
        Self {
            map,
            intensity: 1.0,
            rotation: Quat::IDENTITY,
            blurriness: 0.0,
        }
    }
}
