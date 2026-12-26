#[path = "../examples/support/mod.rs"]
mod support;

use glam::Vec3;
use rustgen_core::*;
use rustgen_render::Renderer;
use support::Target;
use wgpu::TextureFormat::{Rgba8Unorm, Rgba8UnormSrgb};

const N: u32 = 16;

/// The left half shows an unlit quad, the right half the background.
fn halves(r: &mut Renderer, t: &Target, s: &mut Scene) -> [[u8; 3]; 2] {
    s.update();
    let camera = PerspectiveCamera {
        position: Vec3::Z,
        target: Vec3::ZERO,
        ..PerspectiveCamera::new(90., 1., 0.1, 10.)
    };
    r.render(s, &camera, &t.view, t.size);
    let image = t.pixels();
    [N / 4, 3 * N / 4].map(|x| image.get_pixel(x, N / 2).0[..3].try_into().unwrap())
}

fn encoded(linear: Vec3) -> [u8; 3] {
    linear.to_array().map(|v| {
        let v = v.clamp(0., 1.);
        let v = if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(0.41666) - 0.055
        };
        (v * 255.).round() as u8
    })
}

fn close(got: [u8; 3], want: [u8; 3], context: &str) {
    assert!(
        (0..3).all(|i| got[i].abs_diff(want[i]) <= 1),
        "{context}: {got:?} vs {want:?}"
    );
}

fn quad(s: &mut Scene, color: Vec3) -> NodeId {
    let g = s.add_geometry(Geometry::plane(2., 4., 1, 1));
    let m = s.add_material(Material {
        emissive: color,
        ..Material::basic(Vec3::ZERO)
    });
    let left = Transform {
        position: Vec3::NEG_X,
        ..Default::default()
    };
    s.add_mesh(None, left, g, m)
}

/// Behind the background's half of the screen nothing changes, but the frame needs blending.
fn add_transparent(s: &mut Scene) {
    let g = s.add_geometry(Geometry::plane(0.01, 0.01, 1, 1));
    let m = s.add_material(Material {
        alpha: Alpha::Blend,
        opacity: 0.5,
        ..Material::basic(Vec3::ONE)
    });
    let corner = Transform {
        position: Vec3::new(0.9, 0.9, 0.),
        ..Default::default()
    };
    s.add_mesh(None, corner, g, m);
}

#[test]
fn quad_background_and_blended_frame_agree_with_the_curve() {
    let colors = [
        Vec3::ZERO,
        Vec3::splat(0.18),
        Vec3::new(0.9, 0.05, 0.02),
        Vec3::new(0.1, 0.4, 6.),
        Vec3::splat(400.),
    ];
    for format in [Rgba8Unorm, Rgba8UnormSrgb] {
        let (t, mut r) = Target::new(N, N, format);
        for color in colors {
            for blended in [false, true] {
                let mut s = Scene::new();
                s.background = color;
                quad(&mut s, color);
                if blended {
                    add_transparent(&mut s);
                }
                for mode in ToneMapping::ALL {
                    for exposure in [1., 0.35, 2.5] {
                        (r.tone_mapping, r.exposure) = (mode, exposure);
                        let want = encoded(mode.apply(color, exposure));
                        let context = format!("{format:?} {mode:?} x{exposure} blended={blended}");
                        for got in halves(&mut r, &t, &mut s) {
                            close(got, want, &context);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn light_beyond_half_float_stays_white() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    for blended in [false, true] {
        let mut s = Scene::new();
        s.background = Vec3::splat(1e6);
        quad(&mut s, Vec3::splat(1e30));
        if blended {
            add_transparent(&mut s);
        }
        for mode in &ToneMapping::ALL[1..] {
            (r.tone_mapping, r.exposure) = (*mode, 1.);
            for got in halves(&mut r, &t, &mut s) {
                assert!(
                    got.iter().all(|&c| c > 250),
                    "{mode:?} blended={blended}: {got:?}"
                );
            }
        }
    }
}

#[test]
fn changing_the_curve_records_and_uploads_nothing() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    let mut s = Scene::new();
    quad(&mut s, Vec3::ONE);
    halves(&mut r, &t, &mut s);
    r.tone_mapping = ToneMapping::AgX;
    r.exposure = 0.5;
    s.update();
    let stats = r.render(
        &s,
        &PerspectiveCamera::new(90., 1., 0.1, 10.),
        &t.view,
        t.size,
    );
    assert!(!stats.bundle_recorded);
    assert_eq!(stats.uploaded_bytes, 0);
}

#[test]
fn sky_follows_the_curve() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    let mut s = Scene::new();
    let color = Vec3::new(4., 1., 0.25);
    let map = s.add_environment(EnvironmentMap::from_fn(4, 2, |_| color));
    s.backdrop = Some(Backdrop::new(map));
    for mode in ToneMapping::ALL {
        (r.tone_mapping, r.exposure) = (mode, 0.8);
        let want = encoded(mode.apply(color, 0.8));
        for got in halves(&mut r, &t, &mut s) {
            close(got, want, &format!("{mode:?}"));
        }
    }
}

#[test]
fn background_equals_a_quad_at_the_limits() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    for (mode, color, exposure) in [
        // Above the half-float range, then brought back by a small exposure.
        (ToneMapping::Linear, 1e6, 1e-6),
        // Rounds up in half precision.
        (ToneMapping::Linear, 0.349, 1.),
        (ToneMapping::Neutral, -0.25, 1.),
        (ToneMapping::Reinhard, 1.0002, -0.9999),
        (ToneMapping::Cineon, 1e30, 1.),
        (ToneMapping::Cineon, 1., 1e30),
        (ToneMapping::AcesFilmic, 1., 1e30),
    ] {
        for blended in [false, true] {
            let mut s = Scene::new();
            s.background = Vec3::splat(color);
            quad(&mut s, Vec3::splat(color));
            if blended {
                add_transparent(&mut s);
            }
            (r.tone_mapping, r.exposure) = (mode, exposure);
            let [quad, background] = halves(&mut r, &t, &mut s);
            let context = format!("{mode:?} {color} x{exposure} blended={blended}: {quad:?}");
            assert_eq!(quad, background, "{context}");
            if exposure == 1e30 {
                assert_eq!(quad, [255; 3], "{context}");
            }
        }
    }
}

#[test]
fn light_blends_before_the_curve() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    r.tone_mapping = ToneMapping::Reinhard;
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(4., 4., 1, 1));
    let light = |alpha| Material {
        emissive: Vec3::splat(4.),
        opacity: 0.5,
        alpha,
        ..Material::basic(Vec3::ZERO)
    };
    let m = s.add_material(light(Alpha::Opaque));
    s.add_mesh(None, Transform::default(), g, m);
    for _ in 0..2 {
        *s.material_mut(m) = light(Alpha::Opaque);
        close(
            halves(&mut r, &t, &mut s)[0],
            encoded(Vec3::splat(0.8)),
            "opaque",
        );
        *s.material_mut(m) = light(Alpha::Blend);
        close(
            halves(&mut r, &t, &mut s)[0],
            encoded(Vec3::splat(2. / 3.)),
            "blend",
        );
    }
}
