//! Hızlı trigonometri.

/// Dört açının sinüs ve kosinüsü (cephes çokterimlileri, |x| < 1000 için ~1 ulp). Dalsız: derleyici SIMD'ye çevirir.
pub fn sin_cos(x: [f32; 4]) -> ([f32; 4], [f32; 4]) {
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

#[cfg(test)]
mod tests {
    #[test]
    fn matches_the_standard_library() {
        for i in -40_000..40_000 {
            let x = i as f32 * 0.0123;
            let ([s, ..], [c, ..]) = super::sin_cos([x, 0.0, 0.0, 0.0]);
            let (es, ec) = f64::from(x).sin_cos();
            assert!((f64::from(s) - es).abs() < 2e-7, "sin {x}");
            assert!((f64::from(c) - ec).abs() < 2e-7, "cos {x}");
        }
    }
}
