//! Ton eşleme: sınırsız parlaklığı ekranın 0–1 aralığına indirir. Eğriler three.js r188'in
//! `ToneMappingFunctions.js` dosyasındakilerdir; `frame.wgsl` ile aynı kalmalıdır.
use glam::{Mat3, Vec3};

/// three.js `renderer.toneMapping`. Sayılar da three.js sabitleridir (5, `CustomToneMapping`, yok).
#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToneMapping {
    /// 1'i aşan parlaklık kırpılır; pozlama da uygulanmaz.
    #[default]
    None = 0,
    /// Yalnız pozlama, sonra kırpma.
    Linear = 1,
    Reinhard = 2,
    Cineon = 3,
    AcesFilmic = 4,
    AgX = 6,
    Neutral = 7,
}

impl ToneMapping {
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Linear,
        Self::Reinhard,
        Self::Cineon,
        Self::AcesFilmic,
        Self::AgX,
        Self::Neutral,
    ];

    /// three.js sabitinden; bilinmeyen sayı `None` döner.
    pub fn from_three(value: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|&mode| mode as u32 == value)
    }

    /// Doğrusal renkten doğrusal ekran rengine. Eksi ışık siyahtır.
    pub fn apply(self, color: Vec3, exposure: f32) -> Vec3 {
        let clamp = |c: Vec3| c.clamp(Vec3::ZERO, Vec3::ONE);
        // Üst sınır eğrilerdeki karelerin taşmasını önler; orada hepsi çoktan beyazdır.
        let c = (color * exposure).clamp(Vec3::ZERO, Vec3::splat(1e9));
        match self {
            Self::None => color,
            Self::Linear => clamp(c),
            Self::Reinhard => clamp(c / (c + 1.0)),
            Self::Cineon => {
                let c = (c - 0.004).max(Vec3::ZERO);
                (c * (c * 6.2 + 0.5) / (c * (c * 6.2 + 1.7) + 0.06)).powf(2.2)
            }
            Self::AcesFilmic => {
                let c = ACES_IN.transpose() * (c / 0.6);
                let c = (c * (c + 0.0245786) - 0.000090537)
                    / (c * (c * 0.983729 + 0.432951) + 0.238081);
                clamp(ACES_OUT.transpose() * c)
            }
            Self::AgX => {
                let c = (AGX_IN * (TO_REC2020 * c)).max(Vec3::splat(1e-10));
                let c = clamp((c.map(f32::log2) + 12.47393) / (4.026069 + 12.47393));
                let (c2, c4) = (c * c, c * c * c * c);
                let c = 15.5 * c4 * c2 - 40.14 * c4 * c + 31.96 * c4 - 6.868 * c2 * c
                    + 0.4298 * c2
                    + 0.1191 * c
                    - 0.00232;
                let c = (AGX_OUT * c).max(Vec3::ZERO).powf(2.2);
                clamp(FROM_REC2020 * c)
            }
            Self::Neutral => {
                let (start, low) = (0.76, c.min_element());
                let c = c - if low < 0.08 {
                    low - 6.25 * low * low
                } else {
                    0.04
                };
                let peak = c.max_element();
                if peak < start {
                    return c;
                }
                let d = 1.0 - start;
                let new_peak = 1.0 - d * d / (peak + d - start);
                let gray = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
                (c * (new_peak / peak)).lerp(Vec3::splat(new_peak), gray)
            }
        }
    }
}

const fn columns(m: [f32; 9]) -> Mat3 {
    Mat3::from_cols_array(&m)
}
// ACES matrisleri kaynaktaki gibi satır satır yazılı; kullanırken devrilir.
const ACES_IN: Mat3 = columns([
    0.59719, 0.35458, 0.04823, 0.07600, 0.90834, 0.01566, 0.02840, 0.13383, 0.83777,
]);
const ACES_OUT: Mat3 = columns([
    1.60475, -0.53108, -0.07367, -0.10208, 1.10813, -0.00605, -0.00327, -0.07276, 1.07602,
]);
const TO_REC2020: Mat3 = columns([
    0.6274, 0.0691, 0.0164, 0.3293, 0.9195, 0.0880, 0.0433, 0.0113, 0.8956,
]);
const FROM_REC2020: Mat3 = columns([
    1.6605, -0.1246, -0.0182, -0.5876, 1.1329, -0.1006, -0.0728, -0.0083, 1.1187,
]);
const AGX_IN: Mat3 = columns([
    0.856_627_17,
    0.137_318_97,
    0.111_898_21,
    0.095_121_24,
    0.761_242,
    0.076_799_42,
    0.048_251_607,
    0.101_439_04,
    0.811_302_36,
]);
const AGX_OUT: Mat3 = columns([
    1.127_100_6,
    -0.141_329_76,
    -0.141_329_76,
    -0.110_606_64,
    1.157_823_7,
    -0.110_606_64,
    -0.016_493_939,
    -0.016_493_939,
    1.251_936_4,
]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_stay_on_screen_and_rise_with_light() {
        for mode in &ToneMapping::ALL[1..] {
            let mut last = -1.0;
            for i in 0..200 {
                let v = 1e-4 * 1.12f32.powi(i); // 6e5'e kadar
                let gray = mode.apply(Vec3::splat(v), 1.0);
                assert!(gray.is_finite(), "{mode:?} {v}: {gray}");
                assert!(
                    gray.min_element() >= 0.0 && gray.max_element() <= 1.0001,
                    "{mode:?} {v}: {gray}"
                );
                assert!(gray.y >= last - 1e-5, "{mode:?} {v}: {} < {last}", gray.y);
                last = gray.y;
                let red = mode.apply(Vec3::new(v, 0.0, 0.0), 1.0);
                assert!(red.is_finite() && red.max_element() <= 1.0001, "{mode:?}");
            }
            assert!(last > 0.95, "{mode:?} beyaza ulaşmıyor: {last}");
        }
    }

    #[test]
    fn exposure_scales_light_except_without_mapping() {
        let c = Vec3::new(0.3, 0.7, 0.1);
        for mode in &ToneMapping::ALL[1..] {
            assert_eq!(mode.apply(c, 2.0), mode.apply(c * 2.0, 1.0), "{mode:?}");
        }
        assert_eq!(ToneMapping::None.apply(c * 9.0, 2.0), c * 9.0);
    }

    #[test]
    fn numbers_match_three() {
        for (value, mode) in [
            (1, ToneMapping::Linear),
            (4, ToneMapping::AcesFilmic),
            (6, ToneMapping::AgX),
            (7, ToneMapping::Neutral),
        ] {
            assert_eq!(ToneMapping::from_three(value), Some(mode));
        }
        assert_eq!(ToneMapping::from_three(5), None);
    }

    /// three.js r188 WebGPURenderer'ın `bench/models/ton.glb` karelerinden okunan pikseller.
    #[test]
    fn curves_match_three_pixels() {
        let light = [
            (Vec3::ONE, -3),
            (Vec3::X, -1),
            (Vec3::new(1.0, 0.5, 0.1), 0),
            (Vec3::new(0.1, 0.4, 1.0), 2),
            (Vec3::new(0.9, 0.1, 0.8), 4),
        ];
        let table = [
            (
                ToneMapping::Linear,
                1.0,
                [
                    [99, 99, 99],
                    [188, 0, 0],
                    [255, 188, 89],
                    [170, 255, 255],
                    [255, 255, 255],
                ],
            ),
            (
                ToneMapping::Reinhard,
                1.0,
                [
                    [94, 94, 94],
                    [156, 0, 0],
                    [188, 156, 85],
                    [146, 206, 231],
                    [248, 206, 247],
                ],
            ),
            (
                ToneMapping::Cineon,
                1.0,
                [
                    [109, 109, 109],
                    [188, 0, 0],
                    [216, 188, 95],
                    [176, 229, 244],
                    [252, 229, 251],
                ],
            ),
            (
                ToneMapping::AcesFilmic,
                1.0,
                [
                    [101, 101, 101],
                    [201, 0, 6],
                    [231, 199, 119],
                    [218, 238, 250],
                    [255, 245, 255],
                ],
            ),
            (
                ToneMapping::AgX,
                1.0,
                [
                    [111, 111, 111],
                    [188, 56, 43],
                    [206, 173, 126],
                    [192, 222, 243],
                    [255, 238, 253],
                ],
            ),
            (
                ToneMapping::Neutral,
                1.0,
                [
                    [82, 82, 82],
                    [188, 0, 0],
                    [240, 174, 72],
                    [163, 199, 253],
                    [255, 218, 250],
                ],
            ),
            (
                ToneMapping::AgX,
                0.3,
                [
                    [59, 59, 59],
                    [122, 0, 4],
                    [153, 117, 68],
                    [134, 179, 214],
                    [247, 206, 241],
                ],
            ),
            (
                ToneMapping::Neutral,
                3.0,
                [
                    [157, 157, 157],
                    [248, 76, 76],
                    [252, 203, 147],
                    [212, 227, 254],
                    [255, 241, 253],
                ],
            ),
        ];
        for (mode, exposure, pixels) in table {
            for ((color, stops), want) in light.into_iter().zip(pixels) {
                let got = mode.apply(color * 2f32.powi(stops), exposure).to_array();
                for (got, want) in got.into_iter().zip(want) {
                    let got = 255.0
                        * if got <= 0.0031308 {
                            got * 12.92
                        } else {
                            1.055 * got.powf(0.41666) - 0.055
                        };
                    assert!(
                        (got - want as f32).abs() <= 1.0,
                        "{mode:?} x{exposure} {color} 2^{stops}: {got} vs {want}"
                    );
                }
            }
        }
    }
}
