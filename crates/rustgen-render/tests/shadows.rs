#[path = "../examples/support/mod.rs"]
mod support;

use glam::{Quat, Vec3};
use image::RgbaImage;
use rustgen_core::*;
use rustgen_render::{Clustering, FrameStats, Renderer};
use support::Target;
use wgpu::TextureFormat::Rgba8Unorm;

const N: u32 = 256;

fn camera() -> PerspectiveCamera {
    PerspectiveCamera {
        position: Vec3::Z * 8.,
        target: Vec3::ZERO,
        ..PerspectiveCamera::new(90., 1., 0.1, 100.)
    }
}

fn sun() -> Light {
    let direction = Vec3::new(1., 0., 1.).normalize();
    Light::Directional {
        direction,
        color: Vec3::ONE,
        intensity: 2.,
        shadow: Some(Shadow {
            map_size: 256,
            ..Shadow::around(Vec3::ZERO, 5., direction)
        }),
    }
}

fn shadow(light: &mut Light) -> &mut Shadow {
    match light {
        Light::Directional { shadow, .. } | Light::Point { shadow, .. } => shadow.as_mut().unwrap(),
        _ => panic!(),
    }
}

struct Stage {
    scene: Scene,
    floor: NodeId,
    blocker: NodeId,
    material: MaterialId,
    receiver: MaterialId,
}

fn stage(geometry: Geometry) -> Stage {
    let mut scene = Scene::new();
    let receiver = scene.add_material(Material::standard(Vec3::ONE));
    let material = scene.add_material(Material::basic(Vec3::X));
    let plane = scene.add_geometry(Geometry::plane(16., 16., 1, 1));
    let g = scene.add_geometry(geometry);
    let floor = scene.add_mesh(None, Transform::default(), plane, receiver);
    let blocker = scene.add_mesh(None, Transform::at(Vec3::new(1., 0., 2.)), g, material);
    scene.set_shadow(floor, false, true).unwrap();
    scene.set_shadow(blocker, true, false).unwrap();
    scene.lights.push(Light::Ambient {
        color: Vec3::ONE,
        intensity: 0.15,
    });
    scene.lights.push(sun());
    Stage {
        scene,
        floor,
        blocker,
        material,
        receiver,
    }
}

fn cube() -> Stage {
    stage(Geometry::cuboid(1., 1., 1.))
}

struct Test {
    target: Target,
    renderer: Renderer,
    camera: PerspectiveCamera,
}

impl Test {
    fn new() -> Self {
        let (target, renderer) = Target::new(N, N, Rgba8Unorm);
        Self {
            target,
            renderer,
            camera: camera(),
        }
    }
    fn draw(&mut self, s: &mut Scene) -> FrameStats {
        s.update();
        self.renderer
            .render(s, &self.camera, &self.target.view, self.target.size)
    }
    fn image(&mut self, s: &mut Scene) -> RgbaImage {
        self.draw(s);
        self.target.pixels()
    }
    fn check(&mut self, s: &mut Scene, views: u32) -> RgbaImage {
        let stats = self.draw(s);
        assert_eq!(stats.shadow_views, views);
        let got = self.target.pixels();
        let (target, mut fresh) = Target::new(N, N, Rgba8Unorm);
        fresh.render(s, &self.camera, &target.view, target.size);
        assert!(
            got == target.pixels(),
            "cached image differs from a fresh renderer"
        );
        got
    }
}

// At z=0 there are 16 pixels per world unit.
fn sample(img: &RgbaImage, x: f32, y: f32) -> u8 {
    img.get_pixel((128. + 16. * x) as u32, (128. - 16. * y) as u32)[1]
}

#[test]
fn directional_footprint_matches_cpu() {
    let mut t = Test::new();
    let mut s = cube().scene;
    let img = t.image(&mut s);
    assert_eq!(pollster::block_on(t.renderer.read_visible_count()), 2);
    let mut light = s.lights.pop().unwrap();
    let ambient = t.image(&mut s);
    if let Light::Directional { shadow, .. } = &mut light {
        *shadow = None;
    }
    s.lights.push(light);
    let lit = t.image(&mut s);
    let mut counts = [0; 2];
    // Rays toward (1,0,1) intersect the box iff the z intervals overlap
    // and |y| <= 0.5. Avoid the box itself and the PCF boundary.
    let margin = 3. * 10. / 256. * 2f32.sqrt();
    for i in 74..132 {
        for j in 100..156 {
            let x = (i as f32 + 0.5 - 128.) / 16.;
            let y = (127.5 - j as f32) / 16.;
            let overlap = (1.5 - x).min(2.5) - (0.5 - x).max(1.5);
            if overlap.abs() < margin || (y.abs() - 0.5).abs() < margin {
                continue;
            }
            let inside = overlap > 0. && y.abs() < 0.5;
            counts[usize::from(inside)] += 1;
            let expected = if inside { &ambient } else { &lit };
            assert_eq!(img.get_pixel(i, j), expected.get_pixel(i, j), "({x},{y})");
        }
    }
    assert!(counts.iter().all(|&n| n >= 30));
    assert!(sample(&img, -1., 0.) < 80 && sample(&img, -3., 0.) > 150);
}

#[test]
fn asymmetric_point_shadows_on_all_six_faces() {
    let mut t = Test::new();
    let mut scene = Scene::new();
    let wall = scene.add_geometry(Geometry::plane(8., 8., 1, 1));
    let box_id = scene.add_geometry(Geometry::cuboid(0.38, 0.38, 0.2));
    let m = scene.add_material(Material::standard(Vec3::ONE));
    let rotations = [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z]
        .map(|d| Quat::from_rotation_arc(-Vec3::Z, d));
    for rotation in rotations {
        let transform = |position| Transform {
            position: rotation * position,
            rotation,
            ..Default::default()
        };
        let a = scene.add_mesh(None, transform(Vec3::new(0., 0., -4.)), wall, m);
        let b = scene.add_mesh(None, transform(Vec3::new(0.65, 0.35, -2.)), box_id, m);
        scene.set_shadow(a, false, true).unwrap();
        scene.set_shadow(b, true, false).unwrap();
    }
    scene.lights.push(Light::Point {
        color: Vec3::ONE,
        intensity: 2.,
        distance: 10.,
        decay: 0.,
        position: Vec3::ZERO,
        shadow: Some(Shadow {
            map_size: 128,
            far: 3.,
            ..Default::default()
        }),
    });
    for (face, r) in rotations.into_iter().enumerate() {
        // Clip the blocker from the main camera so it cannot hide its own shadow.
        t.camera = PerspectiveCamera {
            target: r * (-Vec3::Z),
            up: r * Vec3::Y,
            ..PerspectiveCamera::new(90., 1., 2.6, 10.)
        };
        assert_eq!(
            t.draw(&mut scene).shadow_views,
            if face == 0 { 6 } else { 0 }
        );
        let img = t.target.pixels();
        for x in [-1, 1] {
            for y in [-1, 1] {
                let c = img.get_pixel((128 + x * 42) as u32, (128 - y * 22) as u32)[1];
                assert!(
                    if x == 1 && y == 1 { c == 0 } else { c > 150 },
                    "face {face}, {x} {y}: {c}"
                );
            }
        }
    }
}

#[test]
fn cast_receive_flags_basic_and_transparent_receivers() {
    let mut t = Test::new();
    let Stage {
        mut scene,
        floor,
        blocker,
        receiver,
        ..
    } = cube();
    for cast in [false, true] {
        for receive in [false, true] {
            scene.set_shadow(blocker, cast, receive).unwrap();
            scene.set_shadow(floor, false, receive).unwrap();
            let img = t.image(&mut scene);
            let c = sample(&img, -1., 0.);
            assert!(if cast && receive { c < 80 } else { c > 150 });
            assert_eq!(pollster::block_on(t.renderer.read_visible_count()), 2);
        }
    }
    scene.material_mut(receiver).alpha = Alpha::Blend;
    scene.material_mut(receiver).opacity = 0.75;
    let img = t.image(&mut scene);
    assert!(sample(&img, -1., 0.) < 80 && sample(&img, -3., 0.) > 130);
    assert_eq!(t.draw(&mut scene).uploaded_bytes, 0);
    scene.material_mut(receiver).shading = Shading::Basic;
    let img = t.image(&mut scene);
    assert_eq!(sample(&img, -1., 0.), sample(&img, -3., 0.));
}

fn mask_texture(s: &mut Scene) -> Map {
    let mut texture = Texture::new(2, 1, [255, 255, 255, 64, 255, 255, 255, 255], true);
    texture.sampler = Sampler {
        mag: Filter::Nearest,
        min: Filter::Nearest,
        mip: None,
        ..Default::default()
    };
    Map::new(s.add_texture(texture))
}

#[test]
fn front_and_double_planes_blend_and_mask_with_uv_transform() {
    let mut t = Test::new();
    let mut plane = Geometry::plane(2., 2., 1, 1);
    plane.ext = plane
        .vertices
        .iter()
        .map(|v| VertexExt {
            color: [0.; 4],
            uv1: [1. - v.uv[0], v.uv[1]],
            ..Default::default()
        })
        .collect();
    let Stage {
        mut scene,
        material,
        ..
    } = stage(plane);
    let pair = |img: &RgbaImage| [sample(img, -1.5, 0.), sample(img, -0.5, 0.)].map(|c| c < 80);
    assert_eq!(pair(&t.image(&mut scene)), [false, false]);
    scene.material_mut(material).side = Side::Double;
    assert_eq!(pair(&t.image(&mut scene)), [true, true]);
    let mut map = mask_texture(&mut scene);
    let m = scene.material_mut(material);
    m.alpha = Alpha::Blend;
    m.opacity = 0.;
    m.vertex_colors = true;
    m.color_map = Some(map);
    assert_eq!(pair(&t.image(&mut scene)), [true, true]);
    scene.material_mut(material).alpha = Alpha::Mask(0.5);
    assert_eq!(pair(&t.check(&mut scene, 1)), [false, true]);
    map.uv_set = 1;
    scene.material_mut(material).color_map = Some(map);
    assert_eq!(pair(&t.image(&mut scene)), [true, false]);
    map.transform[0] = [-1., 0., 1.];
    scene.material_mut(material).color_map = Some(map);
    assert_eq!(pair(&t.image(&mut scene)), [false, true]);
    scene.material_mut(material).alpha = Alpha::Mask(0.1);
    assert_eq!(pair(&t.check(&mut scene, 1)), [true, true]);
    scene.material_mut(material).color_map = None;
    assert_eq!(pair(&t.check(&mut scene, 1)), [true, true]);
    scene.material_mut(material).alpha = Alpha::Mask(1.);
    assert_eq!(pair(&t.check(&mut scene, 1)), [false, false]);
}

#[test]
fn cache_invalidations_match_fresh_images() {
    let mut t = Test::new();
    let Stage {
        mut scene,
        blocker,
        material,
        ..
    } = cube();
    assert_eq!(t.draw(&mut scene).shadow_views, 1);
    assert_eq!(t.draw(&mut scene).shadow_views, 0);
    t.camera.position.x = 0.3;
    t.check(&mut scene, 0);
    if let Light::Directional { color, .. } = &mut scene.lights[1] {
        *color = Vec3::Y;
    }
    t.check(&mut scene, 0);
    shadow(&mut scene.lights[1]).bias = -0.001;
    t.check(&mut scene, 0);
    scene.material_mut(material).color = Vec3::Z;
    assert_eq!(t.draw(&mut scene).shadow_views, 0);
    scene.transform_mut(blocker).position.x -= 0.7;
    t.check(&mut scene, 1);
    if let Light::Directional { direction, .. } = &mut scene.lights[1] {
        *direction = Vec3::new(0.9, 0.1, 1.).normalize();
    }
    t.check(&mut scene, 1);
    scene.set_visible(blocker, false).unwrap();
    t.check(&mut scene, 1);
    scene.set_visible(blocker, true).unwrap();
    t.check(&mut scene, 1);
    scene.set_shadow(blocker, false, false).unwrap();
    t.check(&mut scene, 1);
    scene.set_shadow(blocker, true, false).unwrap();
    t.check(&mut scene, 1);
    scene.material_mut(material).alpha = Alpha::Mask(0.45);
    t.check(&mut scene, 1);
    scene.material_mut(material).alpha = Alpha::Mask(0.7);
    t.check(&mut scene, 1);
    let mut other = cube().scene;
    t.check(&mut other, 1);
    t.check(&mut scene, 1);
}

#[test]
fn multiple_updates_and_independent_light_views() {
    let mut t = Test::new();
    let Stage {
        mut scene, blocker, ..
    } = cube();
    let group = scene.add_group(None, Transform::default());
    t.draw(&mut scene);
    scene.transform_mut(blocker).position.x -= 1.;
    scene.update();
    scene.transform_mut(group).position.y = 1.;
    scene.update();
    let img = t.check(&mut scene, 1);
    assert!(sample(&img, -2., 0.) < 80 && sample(&img, -0.8, 0.) > 150);
    scene.lights.push(Light::Point {
        color: Vec3::ONE,
        intensity: 0.5,
        distance: 0.,
        decay: 0.,
        position: Vec3::Z * 5.,
        shadow: Some(Shadow {
            map_size: 64,
            ..Default::default()
        }),
    });
    t.check(&mut scene, 6);
    shadow(&mut scene.lights[1]).position.y += 0.5;
    t.check(&mut scene, 1);
    if let Light::Point { position, .. } = &mut scene.lights[2] {
        position.x += 1.;
    }
    t.check(&mut scene, 6);
    scene.lights.pop();
    t.check(&mut scene, 0);
    shadow(&mut scene.lights[1]).map_size = 100;
    t.check(&mut scene, 1);
    if let Light::Directional { shadow, .. } = &mut scene.lights[1] {
        *shadow = None;
    }
    let img = t.check(&mut scene, 0);
    assert!(sample(&img, -2., 0.) > 150);
    scene.lights[1] = sun();
    t.check(&mut scene, 1);
    scene.lights.clear();
    t.check(&mut scene, 0);
}

#[test]
fn different_directional_sizes_preserve_each_lights_pixels() {
    let mut t = Test::new();
    let mut s = cube().scene;
    let mut red = sun();
    let mut green = sun();
    if let Light::Directional { color, .. } = &mut red {
        *color = Vec3::X;
    }
    if let Light::Directional {
        color, direction, ..
    } = &mut green
    {
        *color = Vec3::Y;
        direction.y = 0.23;
    }
    shadow(&mut red).map_size = 64;
    shadow(&mut red).radius = 3.;
    shadow(&mut green).map_size = 256;
    s.lights = vec![red.clone(), green.clone()];
    let both = t.image(&mut s);
    shadow(&mut s.lights[0]).map_size = 96;
    assert_eq!(t.draw(&mut s).shadow_views, 1);
    for (channel, light) in [red, green].into_iter().enumerate() {
        s.lights = vec![light];
        let one = t.image(&mut s);
        for (a, b) in both.pixels().zip(one.pixels()) {
            assert_eq!(a[channel], b[channel]);
        }
    }
}

#[test]
fn shadows_outside_the_maps_are_fully_lit() {
    let mut t = Test::new();
    let mut s = cube().scene;
    let full = t.image(&mut s);
    let light = shadow(&mut s.lights[1]);
    light.position.y += 4.;
    light.half_extent = [1.; 2];
    let outside = t.check(&mut s, 1);
    assert!(sample(&full, -1., 0.) < 80);
    assert!(sample(&outside, -1., 0.) > 150);
    // Truncate the map inside the projected box. A clamped out-of-range
    // sample would extend the dark edge into a fully lit region.
    let light = shadow(&mut s.lights[1]);
    light.position.y -= 4.;
    light.half_extent = [0.7, 1.];
    let clipped = t.image(&mut s);
    assert!(sample(&clipped, -1.5, 0.) > 150 && sample(&clipped, -0.5, 0.) < 80);
}

#[test]
fn intensity_radius_and_normal_bias_only_change_sampling() {
    let mut t = Test::new();
    let mut scene = cube().scene;
    let full = t.image(&mut scene);
    shadow(&mut scene.lights[1]).intensity = 0.5;
    let half = t.check(&mut scene, 0);
    shadow(&mut scene.lights[1]).intensity = 0.;
    let none = t.check(&mut scene, 0);
    assert!(sample(&full, -1., 0.) < sample(&half, -1., 0.));
    assert!(sample(&half, -1., 0.) < sample(&none, -1., 0.));
    let s = shadow(&mut scene.lights[1]);
    s.intensity = 1.;
    s.radius = 10.;
    let soft = t.check(&mut scene, 0);
    assert!(sample(&soft, -1., 0.38) > sample(&full, -1., 0.38));
    let s = shadow(&mut scene.lights[1]);
    s.radius = 1.;
    s.normal_bias = 0.6;
    let shifted = t.check(&mut scene, 0);
    assert!(sample(&shifted, -1.7, 0.) > 150 && sample(&full, -1.7, 0.) < 80);
}

#[test]
fn groups_only_depend_on_shadow_state_and_static_frames_upload_nothing() {
    let mut t = Test::new();
    let mut scene = Scene::new();
    let mut light = sun();
    shadow(&mut light).map_size = 32;
    scene.lights.push(light);
    let materials: Vec<_> = (0..8)
        .map(|i| {
            let mut m = Material::standard(Vec3::splat(i as f32 / 8.));
            if i & 1 != 0 {
                m.shading = Shading::Basic;
            }
            m.vertex_colors = i & 2 != 0;
            m.flat_shading = i & 4 != 0;
            scene.add_material(m)
        })
        .collect();
    for i in 0..2000 {
        let g = scene.add_geometry(Geometry::cuboid(0.1, 0.1, 0.1));
        for &m in &materials[..if i < 4 { 8 } else { 1 }] {
            let id = scene.add_mesh(None, Transform::at(Vec3::X * (i % 8) as f32), g, m);
            scene.set_shadow(id, true, false).unwrap();
        }
        if i == 3 {
            let stats = t.draw(&mut scene);
            assert_eq!(stats.shadow_draws, 4);
            assert_eq!(stats.draw_calls, 32);
        }
    }
    let stats = t.draw(&mut scene);
    assert_eq!((stats.shadow_views, stats.shadow_draws), (1, 1));
    let stats = t.draw(&mut scene);
    assert_eq!((stats.shadow_views, stats.shadow_draws), (0, 1));
    assert!(!stats.bundle_recorded);
    assert_eq!(stats.uploaded_bytes, 0);
}

#[test]
fn cube_arrays_share_the_largest_size_and_keep_layers_across_light_reordering() {
    let mut t = Test::new();
    let mut scene = cube().scene;
    let point = |x, size| Light::Point {
        color: Vec3::ONE,
        intensity: 0.4,
        distance: 0.,
        decay: 0.,
        position: Vec3::new(x, 0., 4.),
        shadow: Some(Shadow {
            map_size: size,
            ..Default::default()
        }),
    };
    scene.lights = vec![point(3., 32), sun(), point(-1., 128)];
    assert_eq!(t.draw(&mut scene).shadow_views, 13);
    let mixed = t.target.pixels();
    shadow(&mut scene.lights[0]).map_size = 128;
    assert!(mixed == t.check(&mut scene, 0));
    scene.lights.swap(0, 1);
    t.check(&mut scene, 0);
    scene.lights.remove(0);
    t.check(&mut scene, 0);
    if let Light::Point { position, .. } = &mut scene.lights[1] {
        position.y = 0.75;
    }
    t.check(&mut scene, 6);
}

#[test]
fn receiver_normal_map_changes_the_bias_direction() {
    let mut t = Test::new();
    let Stage {
        mut scene,
        receiver,
        ..
    } = cube();
    shadow(&mut scene.lights[1]).normal_bias = 0.65;
    let flat = t.image(&mut scene);
    // A tangent-space normal parallel to the light keeps the shadow in place.
    let normal = scene.add_texture(Texture::new(1, 1, [218, 128, 218, 255], false));
    scene.material_mut(receiver).normal_map = Some(Map::new(normal));
    let mapped = t.check(&mut scene, 0);
    assert!(sample(&flat, -1.7, 0.) > 150);
    assert!(sample(&mapped, -1.7, 0.) < 80);
    assert!(sample(&mapped, -3., 0.) > 150);
}

#[test]
fn empty_maps_and_unshadowed_lights() {
    let mut t = Test::new();
    let mut empty = Scene::new();
    empty.lights.push(sun());
    let stats = t.draw(&mut empty);
    assert_eq!((stats.shadow_views, stats.shadow_draws), (1, 0));
    assert_eq!(t.draw(&mut empty).shadow_views, 0);
    let Stage {
        mut scene,
        receiver,
        ..
    } = cube();
    scene.material_mut(receiver).emissive = Vec3::Z * 0.3;
    let mut green = sun();
    if let Light::Directional { color, shadow, .. } = &mut green {
        *shadow = None;
        *color = Vec3::Y;
    }
    scene.lights.push(green);
    let both = t.image(&mut scene);
    scene.lights.remove(1);
    let reference = t.image(&mut scene);
    assert_eq!(both.get_pixel(112, 128), reference.get_pixel(112, 128));
    assert!(both.get_pixel(112, 128)[1] > 150 && both.get_pixel(112, 128)[2] > 130);
}

#[test]
fn clustered_materials_and_seven_shadow_views_match_instancing() {
    let Stage { mut scene, .. } = cube();
    scene.lights.push(Light::Point {
        color: Vec3::ONE,
        intensity: 1.,
        distance: 16.,
        decay: 0.,
        position: Vec3::new(-1., 2., 5.),
        shadow: Some(Shadow {
            map_size: 128,
            far: 12.,
            ..Default::default()
        }),
    });
    let mut mask = mask_texture(&mut scene);
    let uv0 = mask;
    mask.uv_set = 1;
    mask.transform[0] = [-0.8, 0., 0.9];
    let map = Map::new(scene.add_texture(Texture::new(1, 1, [160, 192, 228, 255], false)));
    let mut shaded = Material::standard(Vec3::ONE);
    shaded.vertex_colors = true;
    shaded.color_map = Some(mask);
    shaded.normal_map = Some(map);
    shaded.metal_rough_map = Some(map);
    shaded.occlusion_map = Some(map);
    shaded.emissive_map = Some(map);
    shaded.emissive = Vec3::splat(0.1);
    shaded.side = Side::Double;
    shaded.alpha = Alpha::Mask(0.5);
    let mut basic = Material::basic(Vec3::Y);
    basic.color_map = Some(uv0);
    basic.side = Side::Double;
    basic.alpha = Alpha::Mask(0.5);
    let mut glass = Material::basic(Vec3::Z);
    glass.side = Side::Double;
    glass.opacity = 0.35;
    glass.alpha = Alpha::Blend;
    for (i, mut m) in [shaded.clone(), shaded, basic, glass]
        .into_iter()
        .enumerate()
    {
        let mut g = Geometry::plane(1.8, 1.8, 12, 12);
        g.ext = g
            .vertices
            .iter()
            .map(|v| VertexExt {
                color: [v.uv[0], 0.6, 1., 1.],
                tangent: if i == 0 { [0., 1., 0., 1.] } else { [0.; 4] },
                uv1: [v.uv[1], v.uv[0]],
            })
            .collect();
        m.flat_shading = i == 1;
        let material = scene.add_material(m);
        let geometry = scene.add_geometry(g);
        let pos = Vec3::new((i % 2) as f32 * 4. - 2., (i / 2) as f32 * 4. - 2., 1.);
        let id = scene.add_mesh(None, Transform::at(pos), geometry, material);
        scene.set_shadow(id, true, true).unwrap();
    }
    let mut t = Test::new();
    t.renderer.set_clustering(Clustering::Never);
    let reference = t.image(&mut scene);
    t.renderer.set_clustering(Clustering::Always);
    let stats = t.draw(&mut scene);
    assert_eq!((stats.shadow_views, stats.shadow_draws), (7, 4));
    assert_eq!(stats.draw_calls, 7);
    assert!(reference == t.target.pixels());
    assert_eq!(pollster::block_on(t.renderer.read_visible_count()), 6);
    let second = t.draw(&mut scene);
    assert_eq!((second.uploaded_bytes, second.shadow_views), (0, 0));
    assert!(!second.bundle_recorded);
    assert!(reference == t.target.pixels());
}

#[test]
fn clustered_edits_and_scene_switches_match_fresh_renderer() {
    let Stage {
        mut scene,
        blocker,
        material,
        ..
    } = cube();
    let mut t = Test::new();
    t.renderer.set_clustering(Clustering::Always);
    t.check(&mut scene, 1);
    scene.set_visible(blocker, false).unwrap();
    t.check(&mut scene, 1);
    scene.set_visible(blocker, true).unwrap();
    scene.material_mut(material).vertex_colors = true;
    t.check(&mut scene, 1);
    scene.material_mut(material).side = Side::Double;
    t.check(&mut scene, 1);
    let g = scene.add_geometry(Geometry::sphere(0.8, 24, 20));
    let id = scene.add_mesh(None, Transform::at(Vec3::new(-2., 0., 2.)), g, material);
    scene.set_shadow(id, true, true).unwrap();
    t.check(&mut scene, 1);
    scene.remove(blocker).unwrap();
    t.check(&mut scene, 1);
    let mut other = stage(Geometry::cuboid(2., 0.5, 1.)).scene;
    t.check(&mut other, 1);
    t.check(&mut scene, 1);
    for mode in [Clustering::Never, Clustering::Auto, Clustering::Always] {
        t.renderer.set_clustering(mode);
        t.check(&mut scene, 1);
    }
}

#[test]
fn auto_mixed_shadow_slices_and_partial_refresh() {
    let Stage {
        mut scene,
        material,
        ..
    } = stage(Geometry::sphere(0.8, 32, 24));
    scene.lights.push(Light::Point {
        color: Vec3::ONE,
        intensity: 1.,
        distance: 12.,
        decay: 0.,
        position: Vec3::new(2., 2., 5.),
        shadow: Some(Shadow {
            map_size: 64,
            far: 10.,
            ..Default::default()
        }),
    });
    // The large caster remains instanced. Each of the small casters has
    // a different geometry, but all use the same shadow class.
    for i in 0..200 {
        let g = scene.add_geometry(Geometry::cuboid(0.18, 0.18, 0.2));
        let pos = Vec3::new((i % 20) as f32 * 0.3 - 3., (i / 20) as f32 * 0.3 + 1., 1.);
        let id = scene.add_mesh(None, Transform::at(pos), g, material);
        scene.set_shadow(id, true, false).unwrap();
    }
    let mut t = Test::new();
    let stats = t.draw(&mut scene);
    assert_eq!(
        (stats.draw_calls, stats.shadow_draws, stats.shadow_views),
        (3, 2, 7)
    );
    // Only the directional map is dirty. The point maps must stay intact.
    shadow(&mut scene.lights[1]).far += 1.;
    let stats = t.draw(&mut scene);
    assert_eq!(stats.shadow_views, 1);
    let mixed = t.target.pixels();
    t.renderer.set_clustering(Clustering::Never);
    let stats = t.draw(&mut scene);
    assert_eq!(
        (stats.draw_calls, stats.shadow_draws, stats.shadow_views),
        (202, 201, 7)
    );
    assert!(mixed == t.target.pixels());
}

#[test]
fn replace_geometry_and_mask_refresh_cached_shadows() {
    let Stage {
        mut scene,
        material,
        ..
    } = cube();
    let mut t = Test::new();
    t.renderer.set_clustering(Clustering::Always);
    let before = t.image(&mut scene);
    scene.set_geometry(GeometryId(1), Geometry::cuboid(2., 2., 1.));
    let after = t.check(&mut scene, 1);
    assert!(before != after);
    let map = scene.add_texture(Texture::new(1, 1, vec![255; 4], false));
    scene.material_mut(material).alpha = Alpha::Mask(0.5);
    scene.material_mut(material).color_map = Some(Map::new(map));
    t.check(&mut scene, 1);
    scene.set_texture(map, Texture::new(1, 1, vec![0; 4], false));
    assert!(t.check(&mut scene, 1) != after);
    scene.set_texture(map, Texture::new(2, 1, vec![255; 8], false));
    assert!(t.check(&mut scene, 1) == after);
}
