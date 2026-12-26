#![allow(clippy::excessive_precision)] // half.in: JavaScript'in yazdığı basamaklar
use rustgen_core::{
    EnvironmentMap,
    environment::{half, unhalf},
};

// three.js r188 DataUtils.toHalfFloat ile üretilen değerler.
#[test]
fn half_matches_three_js() {
    for (v, bits) in include!("half.in") {
        assert_eq!(half(v), bits, "{v}");
    }
    assert_eq!(half(f32::NAN), 0);
    assert_eq!(half(f32::INFINITY), 0x7bff);
}

#[test]
fn directions_follow_the_equirect_layout() {
    let map = EnvironmentMap::from_fn(8, 4, |d| {
        assert!((d.length() - 1.0).abs() < 1e-6);
        d
    });
    let f = |x: usize, y: usize| map.texels[y * 8 + x].map(|h| h & 0x8000 != 0);
    // İlk satır yukarı; u = 0,5'in hemen sağı +X, +Z tarafı.
    assert_eq!(f(4, 0), [false, false, false, false]);
    assert_eq!(f(4, 3), [false, true, false, false]);
    assert_eq!(f(0, 0), [true, false, true, false]);
    assert_eq!(map.texels.len(), 32);
}

#[test]
fn unhalf_inverts_half_and_shrink_averages_blocks() {
    for h in 0..=u16::MAX {
        // Sonsuz ve NaN dışındaki her değer gidip gelir.
        if h >> 10 & 31 != 31 {
            assert_eq!(half(unhalf(h)), h);
        }
    }
    assert_eq!(unhalf(0x7c00), f32::INFINITY);
    let texels: Vec<_> = (0..15).map(|i| [half(i as f32); 4]).collect();
    let small = EnvironmentMap::new(5, 3, texels).shrink(2);
    assert_eq!((small.width, small.height), (3, 2));
    let red: Vec<_> = small.texels.iter().map(|t| unhalf(t[0])).collect();
    assert_eq!(red, [3.0, 5.0, 6.5, 10.5, 12.5, 14.0]);
}
