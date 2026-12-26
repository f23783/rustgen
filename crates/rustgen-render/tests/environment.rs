#[path = "../examples/support/mod.rs"]
mod support;

use glam::{Quat, Vec3};
use rustgen_core::*;
use rustgen_render::{Clustering, FrameStats, Renderer};
use support::Target;
use wgpu::TextureFormat::{Rgba8Unorm, Rgba8UnormSrgb};

const N: u32 = 65;
fn camera(d: Vec3) -> PerspectiveCamera {
    PerspectiveCamera {
        position: 3. * d,
        target: Vec3::ZERO,
        up: if d.y.abs() > 0.9 { Vec3::Z } else { Vec3::Y },
        ..PerspectiveCamera::new(52., 1., 0.1, 100.)
    }
}

fn render(r: &mut Renderer, t: &Target, s: &mut Scene, c: &PerspectiveCamera) -> FrameStats {
    s.update();
    r.render(s, c, &t.view, t.size)
}
fn center(t: &Target) -> [u8; 3] {
    t.pixels().get_pixel(N / 2, N / 2).0[..3]
        .try_into()
        .unwrap()
}
fn close(got: [u8; 3], want: [u8; 3], epsilon: u8) {
    assert!(
        (0..3).all(|i| got[i].abs_diff(want[i]) <= epsilon),
        "{got:?} vs {want:?}"
    );
}

fn metal(roughness: f32) -> Material {
    Material {
        metalness: 1.,
        roughness,
        ..Material::standard(Vec3::ONE)
    }
}
fn faces(d: Vec3) -> Vec3 {
    let a = d.abs();
    let axis = if a.x > a.y && a.x > a.z {
        Vec3::X
    } else if a.y > a.z {
        Vec3::Y
    } else {
        Vec3::Z
    };
    if axis.dot(d) > 0. {
        axis
    } else {
        Vec3::ONE - axis
    }
}

#[test]
fn cube_faces_and_inverse_rotations() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    let mut s = Scene::new();
    let map = s.add_environment(EnvironmentMap::from_fn(128, 64, faces));
    s.environment = Some(Environment::new(map));
    s.backdrop = Some(Backdrop::new(map));
    let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
    let m = s.add_material(metal(0.));
    let plane = s.add_mesh(None, Transform::default(), g, m);
    let mut first = true;
    for axis in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z] {
        let rotation = Quat::from_scaled_axis(axis * std::f32::consts::FRAC_PI_2);
        s.environment.as_mut().unwrap().rotation = rotation;
        s.backdrop.as_mut().unwrap().rotation = rotation;
        for d in [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
        ] {
            let want = faces(rotation.conjugate() * d)
                .to_array()
                .map(|c| (c * 255.) as u8);
            s.transform_mut(plane).rotation = Quat::from_rotation_arc(Vec3::Z, d);
            let stats = render(&mut r, &t, &mut s, &camera(d));
            assert_eq!(stats.environment_filtered, first);
            first = false;
            close(center(&t), want, 2);
            render(&mut r, &t, &mut s, &camera(-d));
            close(center(&t), want, 2);
        }
    }
}

fn srgb(rgb: Vec3) -> [u8; 3] {
    rgb.to_array().map(|v| {
        ((if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(0.41666) - 0.055
        }) * 255.)
            .round() as u8
    })
}

#[test]
fn uniform_metal_energy_and_cache_lifetime() {
    let (t, mut r) = Target::new(N, N, Rgba8UnormSrgb);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::sphere(1., 32, 32));
    let m = s.add_material(metal(0.));
    s.add_mesh(None, Transform::default(), g, m);
    let color = Vec3::new(0.125, 0.5, 0.75);
    let a = s.add_environment(EnvironmentMap::from_fn(1, 1, |_| color));
    let b = s.add_environment(EnvironmentMap::from_fn(2, 1, |_| Vec3::Y));
    let c = camera(Vec3::Z);
    s.environment = Some(Environment::new(a));
    assert!(render(&mut r, &t, &mut s, &c).environment_filtered);
    for rough in [0., 1.] {
        if rough > 0. {
            s.material_mut(m).roughness = rough;
        }
        let stats = render(&mut r, &t, &mut s, &c);
        assert!(!stats.environment_filtered && !stats.bundle_recorded);
        if rough == 0. {
            assert_eq!(stats.uploaded_bytes, 0);
        }
        // With F0=1, the split sum and multiple scattering sum to 1 at every angle.
        let mut count = 0;
        for p in t.pixels().pixels() {
            if p[2] != 0 {
                close(p.0[..3].try_into().unwrap(), srgb(color), 2);
                count += 1;
            }
        }
        assert!(count > 1500);
    }
    let e = s.environment.as_mut().unwrap();
    e.intensity = 0.5;
    e.rotation = Quat::from_rotation_y(1.);
    let stats = render(&mut r, &t, &mut s, &c);
    assert!(!stats.environment_filtered && !stats.bundle_recorded);
    assert_eq!(stats.uploaded_bytes, 0);
    close(center(&t), srgb(color * 0.5), 2);
    for (map, filtered) in [(b, true), (a, false), (b, false), (a, false)] {
        s.environment = Some(Environment::new(map));
        let stats = render(&mut r, &t, &mut s, &c);
        assert_eq!(stats.environment_filtered, filtered);
        if !filtered {
            assert_eq!(stats.uploaded_bytes, 0);
        }
        close(center(&t), srgb(if map == a { color } else { Vec3::Y }), 2);
    }
    // C leaves the more recently used A resident. B has to be built again.
    let third = s.add_environment(EnvironmentMap::from_fn(7, 3, |_| Vec3::Z));
    for (map, filtered) in [(third, true), (a, false), (b, true)] {
        s.environment = Some(Environment::new(map));
        assert_eq!(
            render(&mut r, &t, &mut s, &c).environment_filtered,
            filtered
        );
    }
    let mut other = Scene::new();
    let map = other.add_environment(EnvironmentMap::from_fn(3, 5, |_| Vec3::X));
    assert_eq!(a, map);
    other.environment = Some(Environment::new(map));
    let g = other.add_geometry(Geometry::plane(1., 1., 1, 1));
    let m = other.add_material(metal(0.));
    other.add_mesh(None, Transform::default(), g, m);
    assert!(render(&mut r, &t, &mut other, &c).environment_filtered);
    close(center(&t), [255, 0, 0], 1);
}

#[test]
fn composition_occlusion_and_transparent_reflection() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    let mut s = Scene::new();
    let c = camera(Vec3::Z);
    s.background = Vec3::Y;
    let a = s.add_environment(EnvironmentMap::from_fn(1, 1, |_| Vec3::Z));
    let b = s.add_environment(EnvironmentMap::from_fn(2, 1, |_| Vec3::X));
    let g = s.add_geometry(Geometry::plane(1., 1., 1, 1));
    let m = s.add_material(metal(0.));
    s.add_mesh(None, Transform::default(), g, m);
    s.backdrop = Some(Backdrop::new(a));
    render(&mut r, &t, &mut s, &c);
    close(center(&t), [0; 3], 1);
    assert_eq!(t.pixels().get_pixel(0, 0).0, [0, 0, 255, 255]);
    s.environment = Some(Environment::new(b));
    render(&mut r, &t, &mut s, &c);
    close(center(&t), [255, 0, 0], 1);
    let ao = s.add_texture(Texture::new(1, 1, vec![0, 0, 0, 255], false));
    s.material_mut(m).occlusion_map = Some(Map::new(ao));
    render(&mut r, &t, &mut s, &c);
    close(center(&t), [0; 3], 1);
    *s.material_mut(m) = Material {
        alpha: Alpha::Blend,
        opacity: 0.5,
        ..metal(0.)
    };
    render(&mut r, &t, &mut s, &c);
    close(center(&t), srgb(Vec3::new(0.5, 0., 0.5)), 2);
    *s.material_mut(m) = Material::basic(Vec3::Y);
    render(&mut r, &t, &mut s, &c);
    close(center(&t), [0, 255, 0], 1);
    let basic = t.pixels();
    s.environment = None;
    render(&mut r, &t, &mut s, &c);
    assert_eq!(t.pixels(), basic);
}

#[test]
fn shadow_combinations_match_fresh_and_clustered() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    let mut s = Scene::new();
    let map = s.add_environment(EnvironmentMap::from_fn(128, 64, |d| (d + 1.) * 0.25));
    let g = s.add_geometry(Geometry::sphere(1., 16, 16));
    let m = s.add_material(metal(0.3));
    let node = s.add_mesh(None, Transform::default(), g, m);
    s.set_shadow(node, true, true).unwrap();
    let c = camera(Vec3::Z);
    let direction = Vec3::new(0., 1., 1.).normalize();
    for shadow in [false, true] {
        s.lights = vec![Light::Directional {
            color: Vec3::ONE,
            intensity: 0.1,
            direction,
            shadow: shadow.then(|| Shadow {
                map_size: 64,
                ..Shadow::around(Vec3::ZERO, 3., direction)
            }),
        }];
        for enabled in [false, true, false] {
            s.environment = enabled.then(|| Environment::new(map));
            r.set_clustering(Clustering::Never);
            render(&mut r, &t, &mut s, &c);
            let reference = t.pixels();
            let (fresh, mut renderer) = Target::new(N, N, Rgba8Unorm);
            render(&mut renderer, &fresh, &mut s, &c);
            assert!(fresh.pixels() == reference);
            r.set_clustering(Clustering::Always);
            render(&mut r, &t, &mut s, &c);
            assert!(
                t.pixels() == reference,
                "shadow={shadow}, environment={enabled}"
            );
        }
    }
}

#[test]
fn backdrop_seam_translation_and_gaussian_blur() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    let mut s = Scene::new();
    let map = s.add_environment(EnvironmentMap::from_fn(256, 128, |d| {
        Vec3::splat(if d.x < -0.99 { 1. } else { 0. })
    }));
    let mut c = camera(Vec3::X);
    s.backdrop = Some(Backdrop::new(map));
    render(&mut r, &t, &mut s, &c);
    let original = t.pixels();
    for x in N / 2 - 5..=N / 2 + 5 {
        assert_eq!(original.get_pixel(x, N / 2)[0], 255);
    }
    c.position += Vec3::splat(12.);
    c.target += Vec3::splat(12.);
    render(&mut r, &t, &mut s, &c);
    assert!(t.pixels() == original);
    // Same resolution for both filters. The first Gaussian and PMREM can
    // share their source. A subsequent Gaussian reuses that input.
    s.environment = Some(Environment::new(map));
    let mut previous = 255;
    for blur in [0.5, 0.9] {
        s.backdrop.as_mut().unwrap().blurriness = blur;
        let stats = render(&mut r, &t, &mut s, &c);
        assert_eq!(stats.environment_filtered, blur == 0.5);
        assert_eq!(
            stats.uploaded_bytes,
            if blur == 0.5 { 256 * 128 * 8 } else { 0 }
        );
        let pixel = center(&t)[0];
        assert!(pixel > 0 && pixel < previous, "{pixel} vs {previous}");
        previous = pixel;
        let stats = render(&mut r, &t, &mut s, &c);
        assert_eq!(stats.uploaded_bytes, 0);
        assert_eq!(center(&t)[0], pixel);
    }
}

#[test]
fn oblique_rays_normal_map_and_roughness() {
    let (t, mut r) = Target::new(N, N, Rgba8Unorm);
    let mut s = Scene::new();
    let gradient = |d: Vec3| (d + 1.) * 0.375;
    let map = s.add_environment(EnvironmentMap::from_fn(256, 128, gradient));
    s.environment = Some(Environment::new(map));
    s.backdrop = Some(Backdrop::new(map));
    let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
    let m = s.add_material(metal(0.));
    let plane = s.add_mesh(None, Transform::default(), g, m);
    // Each component varies within a face, so a mirrored face cannot pass.
    for ray in [
        Vec3::new(1., 0.42, -0.55),
        Vec3::new(-0.33, 1., 0.67),
        Vec3::new(0.72, -0.23, 1.),
    ] {
        for d in [ray.normalize(), -ray.normalize()] {
            s.transform_mut(plane).rotation = Quat::from_rotation_arc(Vec3::Z, d);
            for view in [d, -d] {
                render(&mut r, &t, &mut s, &camera(view));
                close(center(&t), srgb(gradient(d)), 2);
            }
        }
    }
    let c = camera(Vec3::Z);
    s.transform_mut(plane).rotation = Quat::IDENTITY;
    let normal = s.add_texture(Texture::new(1, 1, vec![218, 128, 218, 255], false));
    s.material_mut(m).normal_map = Some(Map::new(normal));
    render(&mut r, &t, &mut s, &c);
    close(center(&t), srgb(gradient(Vec3::X)), 3);
    let spot = s.add_environment(EnvironmentMap::from_fn(256, 128, |d| {
        Vec3::splat(if d.z > 0.98 { 1. } else { 0. })
    }));
    s.environment = Some(Environment::new(spot));
    let mut peak = 256;
    for rough in [0., 0.4, 1.] {
        *s.material_mut(m) = metal(rough);
        render(&mut r, &t, &mut s, &c);
        let next = u32::from(center(&t)[0]);
        assert!(next < peak && next > 0, "roughness {rough}, peak {next}");
        peak = next;
    }
    // Constant ambient radiance is additive, including on a rough conductor.
    s.lights.push(Light::Ambient {
        color: Vec3::X,
        intensity: std::f32::consts::PI * 0.25,
    });
    render(&mut r, &t, &mut s, &c);
    let [red, green, blue] = center(&t);
    assert!(red > green && green == blue && u32::from(green) == peak);
}

#[test]
fn maps_beyond_the_texture_limit_are_averaged_down() {
    let grey = [0x3800, 0x3800, 0x3800, 0x3c00];
    for (w, h) in [(16384, 16), (8, 16384), (9000, 3)] {
        let (t, mut r) = Target::new(N, N, Rgba8Unorm);
        let mut s = Scene::new();
        let map = s.add_environment(EnvironmentMap::new(w, h, vec![grey; (w * h) as usize]));
        s.backdrop = Some(Backdrop::new(map));
        render(&mut r, &t, &mut s, &camera(Vec3::Z));
        close(center(&t), [188; 3], 1);
        s.backdrop = None;
        s.environment = Some(Environment::new(map));
        let g = s.add_geometry(Geometry::plane(9., 9., 1, 1));
        let m = s.add_material(metal(0.));
        s.add_mesh(None, Transform::default(), g, m);
        render(&mut r, &t, &mut s, &camera(Vec3::Z));
        close(center(&t), [188; 3], 1);
    }
}
