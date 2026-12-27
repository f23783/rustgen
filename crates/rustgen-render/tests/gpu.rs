#[path = "../examples/support/mod.rs"]
mod support;

use glam::{Quat, Vec3};
use pollster::block_on;
use rustgen_core::{
    Geometry, Light, Material, PerspectiveCamera, Scene, Shading, Side, Transform, material::hex,
};
use rustgen_render::{Clustering, FrameStats, Renderer};
use support::Target;
use wgpu::TextureFormat::{Rgba8Unorm, Rgba8UnormSrgb};

fn camera() -> PerspectiveCamera {
    let mut c = PerspectiveCamera::new(60., 1., 0.1, 100.);
    c.position = Vec3::new(0., 0., 5.);
    c.target = Vec3::ZERO;
    c
}

fn render(
    renderer: &mut Renderer,
    target: &Target,
    scene: &mut Scene,
    camera: &PerspectiveCamera,
) -> FrameStats {
    scene.update();
    renderer.render(scene, camera, &target.view, target.size)
}

#[test]
fn frustum_matches_cpu_for_five_cameras() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    let mut scene = Scene::with_capacity(20_000);
    let mut cube = Geometry::cuboid(1., 1., 1.);
    for v in &mut cube.vertices {
        v.position[0] += 0.7;
    }
    let offset = scene.add_geometry(Geometry::new(cube.vertices, cube.indices));
    let plane = scene.add_geometry(Geometry::plane(1., 1., 1, 1));
    let material = scene.add_material(Material::basic(Vec3::ONE));
    let mut state = 12345u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.
    };
    let mut nodes = Vec::new();
    for i in 0..20_000 {
        let geometry = if i % 2 == 0 { offset } else { plane };
        let transform = Transform {
            position: (Vec3::new(random(), random(), random()) - 0.5) * 100.,
            scale: Vec3::new(random(), random(), random()) * 2. + 0.1,
            rotation: Quat::from_rotation_y(random() * std::f32::consts::TAU),
        };
        let id = scene.add_mesh(None, transform, geometry, material);
        nodes.push((id, geometry));
    }
    let mut c = camera();
    for i in 0..5 {
        let angle = i as f32 * 1.25;
        c.position = Vec3::new(angle.cos() * 35., 7., angle.sin() * 35.);
        let stats = render(&mut renderer, &target, &mut scene, &c);
        let frustum = c.frustum();
        let count = nodes
            .iter()
            .filter(|&&(id, g)| {
                let [x, y, z, r] = scene.geometries()[g.0 as usize].sphere;
                let world = scene.world(id);
                let m = world.matrix3;
                let scale = m
                    .x_axis
                    .length()
                    .max(m.y_axis.length())
                    .max(m.z_axis.length());
                frustum.intersects_sphere(world.transform_point3(Vec3::new(x, y, z)), r * scale)
            })
            .count() as u32;
        assert!(count > 0 && count < 20_000);
        assert_eq!(stats.draw_calls, 2);
        assert_eq!(block_on(renderer.read_visible_count()), count, "camera {i}");
    }
}

#[test]
fn one_draw_for_a_thousand_materials() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::cuboid(0.1, 0.1, 0.1));
    for i in 0..1000 {
        let m = s.add_material(Material::standard(Vec3::splat(i as f32 / 1000.)));
        s.add_mesh(None, Transform::default(), g, m);
    }
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).draw_calls,
        1
    );
    assert_eq!(block_on(renderer.read_visible_count()), 1000);
}

#[test]
fn uploads_only_changed_data() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::cuboid(0.1, 0.1, 0.1));
    let a = s.add_material(Material::basic(Vec3::ONE));
    let b = s.add_material(Material::basic(Vec3::X));
    let id = s.add_mesh(None, Transform::default(), g, a);
    for _ in 0..1000 {
        s.add_mesh(None, Transform::default(), g, b);
    }
    let mut draw = |scene: &mut Scene| render(&mut renderer, &target, scene, &camera());
    assert!(draw(&mut s).uploaded_bytes >= 1001 * 48);
    assert_eq!(draw(&mut s).uploaded_bytes, 0);
    s.transform_mut(id).position.x += 1.;
    assert_eq!(draw(&mut s).uploaded_bytes, 48);
    s.material_mut(a).color = Vec3::Y;
    assert_eq!(draw(&mut s).uploaded_bytes, 64);
    s.material_mut(a).side = Side::Double;
    assert_eq!(draw(&mut s).draw_calls, 2);
    s.material_mut(b).side = Side::Double;
    assert_eq!(draw(&mut s).draw_calls, 1);
    s.material_mut(b).shading = Shading::Standard;
    assert_eq!(draw(&mut s).draw_calls, 2);
    assert_eq!(block_on(renderer.read_visible_count()), 1001);
}

#[test]
fn updates_between_draws_are_not_lost() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::cuboid(0.1, 0.1, 0.1));
    let m = s.add_material(Material::basic(Vec3::ONE));
    let ids: Vec<_> = (0..1000)
        .map(|_| s.add_mesh(None, Transform::default(), g, m))
        .collect();
    let camera = camera();
    let mut draw = |scene: &Scene| {
        let bytes = renderer
            .render(scene, &camera, &target.view, target.size)
            .uploaded_bytes;
        (bytes, block_on(renderer.read_visible_count()))
    };
    s.update();
    assert_eq!(draw(&s).1, 1000);
    // Two updates, then an empty one: every move must reach the GPU.
    s.transform_mut(ids[0]).position.x = 1e6;
    s.update();
    s.transform_mut(ids[999]).position.x = 1e6;
    s.update();
    s.update();
    assert_eq!(draw(&s).1, 998);
    // One update followed by an empty one uploads only its own range.
    s.transform_mut(ids[500]).position.x = 1e6;
    s.update();
    s.update();
    assert_eq!(draw(&s), (48, 997));
    // Drawing again without an update uploads nothing.
    assert_eq!(draw(&s), (0, 997));
}

#[test]
fn remove_insert_and_hide_subtree() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::cuboid(1., 1., 1.));
    let m = s.add_material(Material::basic(Vec3::ONE));
    let parent = s.add_group(None, Transform::default());
    let mut count = |scene: &mut Scene| {
        render(&mut renderer, &target, scene, &camera());
        block_on(renderer.read_visible_count())
    };
    assert_eq!(count(&mut s), 0);
    let id = s.add_mesh(None, Transform::default(), g, m);
    let child = s.add_mesh(Some(parent), Transform::default(), g, m);
    assert_eq!(count(&mut s), 2);
    s.remove(id).unwrap();
    assert_eq!(count(&mut s), 1);
    s.add_mesh(Some(parent), Transform::default(), g, m);
    assert_eq!(count(&mut s), 2);
    s.set_visible(parent, false).unwrap();
    assert_eq!(count(&mut s), 0);
    s.set_visible(parent, true).unwrap();
    s.set_visible(child, false).unwrap();
    assert_eq!(count(&mut s), 1);
    s.remove(parent).unwrap();
    assert_eq!(count(&mut s), 0);
}

#[test]
fn scaled_rotated_cube_pixels() {
    let (target, mut renderer) = Target::new(128, 128, Rgba8Unorm);
    let mut s = Scene::new();
    let plane = s.add_geometry(Geometry::plane(1., 1., 1, 1));
    let g = s.add_geometry(Geometry::cuboid(1., 1., 1.));
    let red = s.add_material(Material::basic(Vec3::X));
    let green = s.add_material(Material::basic(Vec3::Y));
    s.add_mesh(None, Transform::at(-Vec3::X), plane, green);
    s.add_mesh(
        None,
        Transform {
            position: Vec3::X,
            rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            scale: Vec3::new(2., 0.5, 0.5),
        },
        g,
        red,
    );
    render(&mut renderer, &target, &mut s, &camera());
    let image = target.pixels();
    // At z=0 one world unit spans 22.17 pixels. Only a rotated long axis
    // reaches the top and bottom samples while missing the right sample.
    let pixel = |x, y| image.get_pixel(x, y).0;
    assert_eq!(pixel(42, 64), [0, 255, 0, 255]);
    assert_eq!(pixel(86, 45), [255, 0, 0, 255]);
    assert_eq!(pixel(86, 83), [255, 0, 0, 255]);
    assert_eq!(pixel(96, 64), [0, 0, 0, 255]);
    assert_eq!(pixel(64, 64), [0, 0, 0, 255]);
}

#[test]
fn empty_background_in_both_encodings() {
    for format in [Rgba8Unorm, Rgba8UnormSrgb] {
        let (target, mut renderer) = Target::new(37, 37, format);
        let mut s = Scene::new();
        s.background = hex(0x104ac0);
        let stats = render(&mut renderer, &target, &mut s, &camera());
        assert_eq!(stats.draw_calls, 0);
        assert_eq!(block_on(renderer.read_visible_count()), 0);
        assert!(target.pixels().pixels().all(|p| p.0 == [16, 74, 192, 255]));
    }
}

#[test]
fn back_face_point_cutoff_and_emission() {
    let (target, mut renderer) = Target::new(65, 65, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
    let m = s.add_material(Material::standard(Vec3::ONE));
    s.material_mut(m).emissive = hex(0x000040);
    s.add_mesh(
        None,
        Transform {
            rotation: Quat::from_rotation_y(std::f32::consts::PI),
            ..Default::default()
        },
        g,
        m,
    );
    let mut center = |scene: &mut Scene| {
        render(&mut renderer, &target, scene, &camera());
        target.pixels().get_pixel(32, 32).0
    };
    assert_eq!(center(&mut s), [0, 0, 0, 255]);
    s.material_mut(m).side = Side::Double;
    assert_eq!(center(&mut s), [0, 0, 64, 255]);
    s.lights.push(Light::Point {
        color: Vec3::X,
        intensity: 4.,
        position: Vec3::Z * 2.,
        distance: 1.,
        decay: 2.,
        shadow: None,
    });
    assert_eq!(center(&mut s), [0, 0, 64, 255]);
    if let Light::Point { distance, .. } = &mut s.lights[0] {
        *distance = 0.;
    }
    let [r, g, b, a] = center(&mut s);
    assert!(r.abs_diff(151) <= 2, "red {r}");
    assert_eq!([g, b, a], [0, 64, 255]);
}

use rustgen_core::{Alpha, Filter, Map, Sampler, Texture, VertexExt, Wrap};

fn nearest(w: u32, h: u32, rgba: Vec<u8>, srgb: bool) -> Texture {
    let mut t = Texture::new(w, h, rgba, srgb);
    t.sampler = Sampler {
        mag: Filter::Nearest,
        min: Filter::Nearest,
        mip: None,
        ..Default::default()
    };
    t
}

fn swatch(color: [u8; 4]) -> Texture {
    nearest(1, 1, color.to_vec(), false)
}

fn quarters() -> Texture {
    nearest(
        2,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ],
        true,
    )
}

fn center(renderer: &mut Renderer, target: &Target, s: &mut Scene) -> [u8; 4] {
    render(renderer, target, s, &camera());
    target
        .pixels()
        .get_pixel(target.size.0 / 2, target.size.1 / 2)
        .0
}

#[test]
fn nearest_uv_origin_and_four_corners() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(5., 5., 1, 1));
    let mut m = Material::basic(Vec3::ONE);
    m.color_map = Some(Map::new(s.add_texture(quarters())));
    let id = s.add_material(m);
    s.add_mesh(None, Transform::default(), g, id);
    render(&mut renderer, &target, &mut s, &camera());
    let pixels = target.pixels();
    // Geometry::plane has v=0 at the bottom.
    assert_eq!(pixels.get_pixel(10, 54).0, [255, 0, 0, 255]);
    assert_eq!(pixels.get_pixel(54, 54).0, [0, 255, 0, 255]);
    assert_eq!(pixels.get_pixel(10, 10).0, [0, 0, 255, 255]);
    assert_eq!(pixels.get_pixel(54, 10).0, [255; 4]);
}

#[test]
fn srgb_and_linear_pages_survive_growth() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(1.5, 1.5, 1, 1));
    let mut ids = Vec::new();
    for (i, srgb) in [true, false].into_iter().enumerate() {
        let mut m = Material::basic(Vec3::ONE);
        m.color_map = Some(Map::new(s.add_texture(nearest(
            1,
            1,
            vec![128, 128, 128, 255],
            srgb,
        ))));
        let id = s.add_material(m);
        ids.push(id);
        s.add_mesh(None, Transform::at(Vec3::X * (i as f32 * 2. - 1.)), g, id);
    }
    let check = || {
        let pixels = target.pixels();
        assert!(pixels.get_pixel(21, 32)[0].abs_diff(128) <= 1);
        assert!(pixels.get_pixel(43, 32)[0].abs_diff(188) <= 1);
    };
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).draw_calls,
        2
    );
    check();
    let new = s.add_texture(swatch([255, 0, 0, 255]));
    // Only the two-layer linear page was rebuilt.
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).uploaded_bytes,
        8
    );
    check();
    s.material_mut(ids[1]).color_map = Some(Map::new(new));
    render(&mut renderer, &target, &mut s, &camera());
    assert_eq!(target.pixels().get_pixel(43, 32).0, [255, 0, 0, 255]);
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).uploaded_bytes,
        0
    );
}

#[test]
fn page_and_sampler_batching() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(0.3, 0.3, 1, 1));
    let add = |scene: &mut Scene, t: Texture, i: u32| {
        let mut m = Material::basic(Vec3::ONE);
        m.color_map = Some(Map::new(scene.add_texture(t)));
        let id = scene.add_material(m);
        let pos = Vec3::new((i % 10) as f32 - 4.5, (i / 10) as f32 - 4.5, 0.) * 0.5;
        scene.add_mesh(None, Transform::at(pos), g, id);
    };
    for i in 0..100 {
        add(&mut s, swatch([i as u8, 0, 0, 255]), i);
    }
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).draw_calls,
        1
    );
    assert_eq!(block_on(renderer.read_visible_count()), 100);
    let pixels = target.pixels();
    assert!(pixels.get_pixel(57, 7)[0] > pixels.get_pixel(7, 57)[0]);
    add(&mut s, nearest(2, 1, vec![255; 8], false), 100);
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).draw_calls,
        2
    );
    let mut clamped = swatch([255; 4]);
    clamped.sampler.wrap_u = Wrap::Clamp;
    add(&mut s, clamped, 101);
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).draw_calls,
        3
    );
    // required_limits keeps WebGPU's default array layer limit.
    let limit = wgpu::Limits::default().max_texture_array_layers;
    for i in 101..=limit {
        add(&mut s, swatch([0, 0, 255, 255]), i + 1);
    }
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).draw_calls,
        4
    );
}

#[test]
fn alpha_test_equality_opacity_and_vertex_color() {
    let (target, mut renderer) = Target::new(33, 33, Rgba8Unorm);
    let mut s = Scene::new();
    let mut plane = Geometry::plane(3., 3., 1, 1);
    plane.ext = vec![
        VertexExt {
            color: [0., 1., 0., 0.5],
            ..Default::default()
        };
        4
    ];
    let g = s.add_geometry(plane);
    let mut m = Material::basic(Vec3::ONE);
    m.vertex_colors = true;
    m.alpha = Alpha::Mask(0.5);
    m.opacity = 0.;
    m.color_map = Some(Map::new(s.add_texture(swatch([255; 4]))));
    let id = s.add_material(m);
    s.add_mesh(None, Transform::default(), g, id);
    assert_eq!(center(&mut renderer, &target, &mut s), [0, 0, 0, 255]);
    s.material_mut(id).alpha = Alpha::Mask(0.49);
    assert_eq!(center(&mut renderer, &target, &mut s), [0, 255, 0, 255]);
    let transparent = s.add_texture(swatch([255, 255, 255, 0]));
    s.material_mut(id).color_map = Some(Map::new(transparent));
    assert_eq!(center(&mut renderer, &target, &mut s), [0, 0, 0, 255]);
    s.material_mut(id).alpha = Alpha::Opaque;
    assert_eq!(center(&mut renderer, &target, &mut s), [0, 255, 0, 255]);
}

fn blend(color: Vec3) -> Material {
    let mut m = Material::basic(color);
    m.alpha = Alpha::Blend;
    m.opacity = 0.5;
    m
}

#[test]
fn blend_sorted_in_linear_space_and_stable_on_ties() {
    for reverse in [true, false] {
        let (target, mut renderer) =
            Target::new(65, 65, if reverse { Rgba8Unorm } else { Rgba8UnormSrgb });
        let mut s = Scene::new();
        let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
        let red = s.add_material(blend(Vec3::X));
        let blue = s.add_material(blend(Vec3::Z));
        let mut planes = [(red, 1.), (blue, -1.)];
        if reverse {
            planes.reverse();
        }
        let ids = planes.map(|(m, z)| s.add_mesh(None, Transform::at(Vec3::Z * z), g, m));
        s.add_mesh(None, Transform::at(Vec3::X * 100.), g, red);
        let stats = render(&mut renderer, &target, &mut s, &camera());
        assert_eq!(stats.draw_calls, 1);
        assert_eq!(block_on(renderer.read_visible_count()), 2);
        let [r, green, b, a] = target.pixels().get_pixel(32, 32).0;
        assert!(r.abs_diff(188) <= 1 && b.abs_diff(137) <= 1, "{r} {b}");
        assert_eq!([green, a], [0, 255]);
        for id in ids {
            s.transform_mut(id).position.z = 0.;
        }
        let [r, _, b, _] = center(&mut renderer, &target, &mut s);
        assert_eq!(r > b, reverse);
        let green = s.add_material(Material::basic(Vec3::Y));
        s.add_mesh(None, Transform::at(Vec3::Z * 2.), g, green);
        assert_eq!(center(&mut renderer, &target, &mut s), [0, 255, 0, 255]);
        assert_eq!(block_on(renderer.read_visible_count()), 3);
    }
}

#[test]
fn double_blend_keeps_objects_back_to_front() {
    let (target, mut renderer) = Target::new(65, 65, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
    let mut red = blend(Vec3::X);
    red.side = Side::Double;
    let red = s.add_material(red);
    let blue = s.add_material(blend(Vec3::Z));
    s.add_mesh(
        None,
        Transform {
            rotation: Quat::from_rotation_y(std::f32::consts::PI),
            position: Vec3::Z,
            ..Default::default()
        },
        g,
        red,
    );
    s.add_mesh(None, Transform::default(), g, blue);
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).draw_calls,
        3
    );
    assert_eq!(block_on(renderer.read_visible_count()), 2);
    // The near object shows its back face and still covers the far one, as in three.js.
    let [r, _, b, _] = target.pixels().get_pixel(32, 32).0;
    assert!(r.abs_diff(188) <= 1 && b.abs_diff(137) <= 1, "{r} {b}");
}

#[test]
fn uv1_transform_and_default_ext() {
    let (target, mut renderer) = Target::new(33, 33, Rgba8Unorm);
    let mut s = Scene::new();
    let mut plane = Geometry::plane(3., 3., 1, 1);
    let plain = s.add_geometry(plane.clone());
    plane.ext = vec![
        VertexExt {
            uv1: [0.75, 0.25],
            ..Default::default()
        };
        4
    ];
    let g = s.add_geometry(plane);
    let mut m = Material::basic(Vec3::ONE);
    let mut map = Map::new(s.add_texture(quarters()));
    map.uv_set = 1;
    m.color_map = Some(map);
    m.vertex_colors = true;
    let id = s.add_material(m);
    let node = s.add_mesh(None, Transform::default(), g, id);
    assert_eq!(center(&mut renderer, &target, &mut s), [0, 255, 0, 255]);
    map.transform = [[0., 1., 0.], [0., -1., 1.]];
    s.material_mut(id).color_map = Some(map);
    assert_eq!(center(&mut renderer, &target, &mut s), [0, 0, 255, 255]);
    s.remove(node).unwrap();
    s.add_mesh(None, Transform::default(), plain, id);
    assert_eq!(center(&mut renderer, &target, &mut s), [255, 0, 0, 255]);
}

fn sun(direction: Vec3, color: Vec3) -> Light {
    Light::Directional {
        direction,
        color,
        intensity: 2.,
        shadow: None,
    }
}

#[test]
fn tangent_and_derivative_frames_use_supplied_normal_scale() {
    let (target, mut renderer) = Target::new(65, 65, Rgba8Unorm);
    let mut s = Scene::new();
    let mut plane = Geometry::plane(2., 2., 1, 1);
    let derived = s.add_geometry(plane.clone());
    // Rotated tangent frame: tangent +Y, bitangent -X.
    plane.ext = vec![
        VertexExt {
            tangent: [0., 1., 0., 1.],
            ..Default::default()
        };
        4
    ];
    let tangent = s.add_geometry(plane);
    let mut m = Material::standard(Vec3::ONE);
    m.normal_map = Some(Map::new(s.add_texture(swatch([128, 255, 128, 255]))));
    // RGBA8 cannot encode exactly 0.5. Isolate Y instead of adding a grazing X component.
    m.normal_scale[0] = 0.;
    let id = s.add_material(m);
    let node = s.add_mesh(None, Transform::default(), derived, id);
    s.lights = vec![
        sun(Vec3::Y, Vec3::X),
        sun(-Vec3::Y, Vec3::Y),
        sun(-Vec3::X, Vec3::Z),
    ];
    let [r, g, b, _] = center(&mut renderer, &target, &mut s);
    assert!(r > 190 && g < 10 && b < 10, "{r} {g} {b}");
    s.material_mut(id).normal_scale[1] = -1.;
    let [r, g, b, _] = center(&mut renderer, &target, &mut s);
    assert!(g > 190 && r < 10 && b < 10, "{r} {g} {b}");
    s.material_mut(id).normal_scale[1] = 1.;
    s.remove(node).unwrap();
    s.add_mesh(None, Transform::default(), tangent, id);
    let [r, g, b, _] = center(&mut renderer, &target, &mut s);
    assert!(b > 190 && g < 10 && r < 10, "{r} {g} {b}");
}

#[test]
fn ao_attenuates_only_indirect_light_including_specular() {
    let (target, mut renderer) = Target::new(65, 65, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(3., 3., 1, 1));
    let mut m = Material::standard(Vec3::ONE);
    m.occlusion_map = Some(Map::new(s.add_texture(swatch([0, 255, 255, 255]))));
    m.emissive_map = Some(Map::new(s.add_texture(swatch([0, 0, 128, 255]))));
    m.emissive = Vec3::splat(0.5);
    let id = s.add_material(m);
    s.add_mesh(None, Transform::default(), g, id);
    s.lights = vec![
        Light::Ambient {
            color: Vec3::X,
            intensity: 1.,
        },
        sun(Vec3::Z, Vec3::Y),
    ];
    for metalness in [0., 1.] {
        s.material_mut(id).metalness = metalness;
        s.material_mut(id).occlusion_strength = 0.;
        let [r, g, b, _] = center(&mut renderer, &target, &mut s);
        assert!(r > 50 && g > 50 && b.abs_diff(137) <= 1, "{r} {g} {b}");
        s.material_mut(id).occlusion_strength = 1.;
        assert_eq!(center(&mut renderer, &target, &mut s), [0, g, b, 255]);
    }
}

#[test]
fn flat_normals_and_metal_rough_channels() {
    let (target, mut renderer) = Target::new(65, 65, Rgba8Unorm);
    let mut s = Scene::new();
    let mut plane = Geometry::plane(2., 2., 1, 1);
    for v in &mut plane.vertices {
        v.normal = Vec3::X.to_array();
    }
    let g = s.add_geometry(plane);
    let mut m = Material::standard(Vec3::new(0.4, 0.1, 0.05));
    m.metalness = 1.;
    m.metal_rough_map = Some(Map::new(s.add_texture(swatch([1, 192, 64, 255]))));
    let id = s.add_material(m);
    s.add_mesh(None, Transform::default(), g, id);
    s.lights.push(sun(Vec3::Z, Vec3::ONE));
    assert_eq!(center(&mut renderer, &target, &mut s), [0, 0, 0, 255]);
    let m = s.material_mut(id);
    m.flat_shading = true;
    let mapped = center(&mut renderer, &target, &mut s);
    assert!(mapped[0] > 100);
    let m = s.material_mut(id);
    m.metal_rough_map = None;
    m.metalness = 64. / 255.;
    m.roughness = 192. / 255.;
    let plain = center(&mut renderer, &target, &mut s);
    assert!(
        mapped.iter().zip(plain).all(|(&a, b)| a.abs_diff(b) <= 1),
        "{mapped:?} {plain:?}"
    );
}

#[test]
fn node_only_changes_skip_geometry_upload() {
    let (target, mut renderer) = Target::new(33, 33, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(2., 2., 64, 64));
    let mut m = Material::basic(Vec3::ONE);
    m.vertex_colors = true;
    let id = s.add_material(m);
    s.add_mesh(None, Transform::default(), g, id);
    let mut draw = |s: &mut Scene| render(&mut renderer, &target, s, &camera()).uploaded_bytes;
    assert!(draw(&mut s) > 300_000);
    let second = s.add_mesh(None, Transform::default(), g, id);
    // World, mesh, batch per node, one base and one indirect draw.
    assert_eq!(draw(&mut s), 2 * (48 + 16 + 4) + 4 + 20);
    s.set_visible(second, false).unwrap();
    assert_eq!(draw(&mut s), 2 * (48 + 16 + 4) + 4 + 20);
    s.remove(second).unwrap();
    assert_eq!(draw(&mut s), 48 + 16 + 4 + 4 + 20);
}

#[test]
fn minified_checker_averages_in_linear_space() {
    let (target, mut renderer) = Target::new(65, 65, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
    let rgba: Vec<u8> = (0..128 * 128)
        .flat_map(|i| {
            let c = if (i + i / 128) % 2 == 0 { 255 } else { 0 };
            [c, c, c, 255]
        })
        .collect();
    let mut t = nearest(128, 128, rgba, true);
    let mut m = Material::basic(Vec3::ONE);
    m.color_map = Some(Map::new(s.add_texture(t.clone())));
    let id = s.add_material(m);
    s.add_mesh(None, Transform::at(-Vec3::Z * 8.), g, id);
    let raw = center(&mut renderer, &target, &mut s);
    assert!(raw[0] == 0 || raw[0] == 255);
    t.sampler.mip = Some(Filter::Linear);
    let mip = s.add_texture(t);
    s.material_mut(id).color_map = Some(Map::new(mip));
    render(&mut renderer, &target, &mut s, &camera());
    let pixels = target.pixels();
    for y in 29..36 {
        for x in 29..36 {
            let p = pixels.get_pixel(x, y);
            assert!(p[0].abs_diff(188) <= 2, "{p:?}");
        }
    }
}

#[test]
fn two_thousand_geometries_bundle_and_frustum() {
    let (target, mut renderer) = Target::new(256, 256, Rgba8Unorm);
    let mut s = Scene::new();
    let red = s.add_material(Material::basic(Vec3::X));
    let green = s.add_material(Material::basic(Vec3::Y));
    let mut centers = Vec::new();
    let mut c = camera();
    let unit = 10. / (256. * c.projection().y_axis.y);
    for i in 0..2000 {
        let x = i % 50 * 6 - 19;
        let y = i / 50 * 6 + 11;
        let plane = Geometry::plane(unit * 4., unit * 4., 1, 1);
        let radius = plane.sphere[3];
        let g = s.add_geometry(plane);
        let pos = Vec3::new(x as f32 - 127.5, 127.5 - y as f32, 0.) * unit;
        let m = if i % 2 == 0 { red } else { green };
        s.add_mesh(None, Transform::at(pos), g, m);
        centers.push((pos, radius, x, y, m));
    }
    for frame in 0..3 {
        if frame == 2 {
            c.position.x = 2.;
            c.target.x = 2.;
        }
        let stats = render(&mut renderer, &target, &mut s, &c);
        assert_eq!(stats.draw_calls, 1);
        if frame != 0 {
            assert_eq!(stats.uploaded_bytes, 0);
        }
        let frustum = c.frustum();
        let count = centers
            .iter()
            .filter(|&&(p, r, ..)| frustum.intersects_sphere(p, r))
            .count();
        assert!(count > 0 && count < 2000);
        assert_eq!(block_on(renderer.read_visible_count()), count as u32);
        if frame < 2 {
            let pixels = target.pixels();
            for &(_, _, x, y, m) in &centers {
                if (0..256).contains(&x) {
                    let expected = if m == red {
                        [255, 0, 0, 255]
                    } else {
                        [0, 255, 0, 255]
                    };
                    assert_eq!(pixels.get_pixel(x as u32, y as u32).0, expected, "{x},{y}");
                }
            }
        }
    }
}

#[test]
fn five_thousand_static_draws_reuse_one_recording() {
    let (target, mut renderer) = Target::new(32, 32, Rgba8Unorm);
    let mut s = Scene::with_capacity(5000);
    let m = s.add_material(Material::basic(Vec3::X));
    for i in 0..5000 {
        let g = s.add_geometry(Geometry::plane(0.5, 0.5, 1, 1));
        s.add_mesh(None, Transform::at(Vec3::X * i as f32), g, m);
    }
    let mut draw = |s: &mut Scene| render(&mut renderer, &target, s, &camera());
    let first = draw(&mut s);
    assert!(first.bundle_recorded);
    assert_eq!(first.draw_calls, 1);
    let second = draw(&mut s);
    assert!(!second.bundle_recorded);
    assert_eq!(second.draw_calls, 1);
    assert_eq!(second.uploaded_bytes, 0);
    s.material_mut(m).color = Vec3::Y;
    assert!(!draw(&mut s).bundle_recorded);
    assert_eq!(target.pixels().get_pixel(16, 16).0, [0, 255, 0, 255]);
    s.material_mut(m).side = Side::Double;
    assert!(draw(&mut s).bundle_recorded);
    assert!(!draw(&mut s).bundle_recorded);
}

#[test]
fn mapped_blend_uses_sphere_depth_and_refreshes_after_alpha_changes() {
    let (target, mut renderer) = Target::new(65, 65, Rgba8Unorm);
    let mut s = Scene::new();
    let mut plane = Geometry::plane(2., 2., 1, 1);
    let g = s.add_geometry(plane.clone());
    for v in &mut plane.vertices {
        v.position[2] += 2.;
    }
    let shifted = s.add_geometry(Geometry::new(plane.vertices, plane.indices));
    let mut red = blend(Vec3::X);
    red.color_map = Some(Map::new(s.add_texture(swatch([255, 255, 255, 128]))));
    let red = s.add_material(red);
    let blue = s.add_material(blend(Vec3::Z));
    s.add_mesh(None, Transform::at(-Vec3::Z), shifted, red);
    s.add_mesh(None, Transform::default(), g, blue);
    // Red's origin is behind blue, but its sphere center is in front.
    let [r, _, b, _] = center(&mut renderer, &target, &mut s);
    assert!(r.abs_diff(137) <= 1 && b.abs_diff(165) <= 1, "{r} {b}");
    s.material_mut(red).alpha = Alpha::Opaque;
    assert_eq!(center(&mut renderer, &target, &mut s), [255, 0, 0, 255]);
    assert_eq!(block_on(renderer.read_visible_count()), 2);
    s.material_mut(blue).alpha = Alpha::Opaque;
    assert_eq!(center(&mut renderer, &target, &mut s), [255, 0, 0, 255]);
    s.material_mut(red).alpha = Alpha::Blend;
    let [r, _, b, _] = center(&mut renderer, &target, &mut s);
    assert!(r.abs_diff(137) <= 1 && b.abs_diff(224) <= 1, "{r} {b}");
    assert_eq!(block_on(renderer.read_visible_count()), 2);
}

#[test]
fn clustered_visibility_counts_nodes_across_workgroups() {
    let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
    renderer.set_clustering(Clustering::Always);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::sphere(0.4, 16, 12));
    let m = s.add_material(Material::basic(Vec3::Y));
    let mut seed = 81u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed as f32 / u32::MAX as f32 - 0.5) * 20.
    };
    let centers: Vec<_> = (0..300)
        .map(|_| {
            let p = Vec3::new(random(), random(), random());
            s.add_mesh(None, Transform::at(p), g, m);
            p
        })
        .collect();
    let [x, y, z, r] = s.geometries()[0].sphere;
    for i in -2..=2 {
        let mut c = camera();
        c.position.x = i as f32 * 4.;
        let f = c.frustum();
        let expected = centers
            .iter()
            .filter(|&&p| f.intersects_sphere(p + Vec3::new(x, y, z), r))
            .count();
        render(&mut renderer, &target, &mut s, &c);
        assert_eq!(block_on(renderer.read_visible_count()), expected as u32);
    }
}

#[test]
fn clustered_last_item_in_second_dispatch_row() {
    let (target, mut renderer) = Target::new(16, 16, Rgba8Unorm);
    renderer.set_clustering(Clustering::Always);
    let mut s = Scene::with_capacity(65537);
    let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
    let m = s.add_material(Material::basic(Vec3::X));
    for _ in 0..65536 {
        s.add_mesh(None, Transform::at(Vec3::X * 100.), g, m);
    }
    let last = s.add_mesh(None, Transform::default(), g, m);
    render(&mut renderer, &target, &mut s, &camera());
    assert_eq!(block_on(renderer.read_visible_count()), 1);
    assert_eq!(target.pixels().get_pixel(8, 8).0, [255, 0, 0, 255]);
    s.transform_mut(last).position.x = 100.;
    let stats = render(&mut renderer, &target, &mut s, &camera());
    assert_eq!(stats.uploaded_bytes, 48);
    assert!(!stats.bundle_recorded);
    assert_eq!(block_on(renderer.read_visible_count()), 0);
}

#[test]
fn auto_mixes_four_large_groups_with_two_cluster_classes() {
    let (target, mut renderer) = Target::new(128, 128, Rgba8Unorm);
    let mut s = Scene::new();
    let a = s.add_material(Material::basic(Vec3::X));
    let mut blue = Material::basic(Vec3::Z);
    blue.side = Side::Double;
    let b = s.add_material(blue);
    let c = camera();
    let add_large = |s: &mut Scene, row| {
        let g = s.add_geometry(Geometry::plane(0.2, 0.2, 1, 1));
        for i in 0..1000 {
            let pos = Vec3::new(i as f32 * 0.25 - 2., -2. + row as f32 * 0.25, 0.);
            s.add_mesh(None, Transform::at(pos), g, a);
        }
    };
    for row in 0..4 {
        add_large(&mut s, row);
    }
    assert_eq!(render(&mut renderer, &target, &mut s, &c).draw_calls, 4);
    for i in 0..200 {
        let g = s.add_geometry(Geometry::plane(0.15, 0.15, 1, 1));
        let pos = Vec3::new((i % 20) as f32 * 0.2 - 2., (i / 20) as f32 * 0.2, 0.);
        s.add_mesh(None, Transform::at(pos), g, if i % 2 == 0 { a } else { b });
    }
    // A surviving instanced group after the compacted range.
    add_large(&mut s, 4);
    let stats = render(&mut renderer, &target, &mut s, &c);
    assert_eq!(stats.draw_calls, 7);
    let pixels = target.pixels();
    let visible = block_on(renderer.read_visible_count());
    renderer.set_clustering(Clustering::Never);
    assert_eq!(render(&mut renderer, &target, &mut s, &c).draw_calls, 205);
    assert_eq!(block_on(renderer.read_visible_count()), visible);
    assert!(target.pixels() == pixels);
}

#[test]
fn empty_and_degenerate_clusters_do_not_issue_draws() {
    let (target, mut renderer) = Target::new(16, 16, Rgba8Unorm);
    renderer.set_clustering(Clustering::Always);
    let mut s = Scene::new();
    let a = s.add_material(Material::basic(Vec3::X));
    let mut plane = Geometry::plane(2., 2., 1, 1);
    plane.indices = vec![0, 1, 0, 2, 2, 2];
    for shape in [Geometry::new(vec![], vec![]), plane] {
        let g = s.add_geometry(shape);
        s.add_mesh(None, Transform::default(), g, a);
    }
    let stats = render(&mut renderer, &target, &mut s, &camera());
    assert_eq!(stats.draw_calls, 0);
    assert_eq!(block_on(renderer.read_visible_count()), 0);
}

// Equal depths resolve by draw order, so that order must not depend on the GPU schedule.
#[test]
fn clustered_coplanar_surfaces_do_not_flicker() {
    let (target, mut renderer) = Target::new(512, 512, Rgba8Unorm);
    let mut s = Scene::new();
    let colors = [Vec3::X, Vec3::Y].map(|c| s.add_material(Material::basic(c)));
    for i in 0..225 {
        let at = Vec3::new((i % 15) as f32 - 7., (i / 15) as f32 - 7., 0.) * 0.38;
        for (k, m) in colors.into_iter().enumerate() {
            let size = 0.3 + 0.0001 * (2 * i + k) as f32;
            let g = s.add_geometry(Geometry::plane(
                size,
                size,
                1 + (i % 5) as u32,
                1 + k as u32,
            ));
            s.add_mesh(None, Transform::at(at), g, m);
        }
    }
    for mode in [Clustering::Never, Clustering::Auto, Clustering::Always] {
        renderer.set_clustering(mode);
        render(&mut renderer, &target, &mut s, &camera());
        let first = target.pixels();
        for _ in 0..12 {
            render(&mut renderer, &target, &mut s, &camera());
            assert!(target.pixels() == first, "{mode:?}");
        }
    }
}

#[test]
fn replaced_scene_at_the_same_address_is_uploaded_again() {
    let build = |extra: usize| {
        let mut s = Scene::new();
        let m = s.add_material(Material::basic(Vec3::ONE));
        for i in 0..=extra {
            let g = s.add_geometry(Geometry::plane(1. + extra as f32, 1., 1, 1));
            s.add_mesh(None, Transform::at(Vec3::Y * i as f32), g, m);
        }
        s
    };
    for mode in [Clustering::Never, Clustering::Always] {
        let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
        renderer.set_clustering(mode);
        let mut s = build(0);
        render(&mut renderer, &target, &mut s, &camera());
        s = build(2);
        render(&mut renderer, &target, &mut s, &camera());
        let reused = target.pixels();
        let (target, mut renderer) = Target::new(64, 64, Rgba8Unorm);
        renderer.set_clustering(mode);
        render(&mut renderer, &target, &mut s, &camera());
        assert!(reused == target.pixels(), "{mode:?}");
    }
}

#[test]
fn replace_geometry_ext_and_mesh() {
    let (target, mut renderer) = Target::new(33, 33, Rgba8Unorm);
    for mode in [Clustering::Never, Clustering::Always] {
        renderer.set_clustering(mode);
        let mut s = Scene::new();
        let plane = || Geometry::plane(3., 3., 1, 1);
        let g = s.add_geometry(plane());
        let red = s.add_material(Material::basic(Vec3::X));
        let mut colors = Material::basic(Vec3::ONE);
        colors.vertex_colors = true;
        let white = s.add_material(colors);
        let id = s.add_mesh(None, Transform::default(), g, red);
        let mut pixel = |s: &mut Scene| center(&mut renderer, &target, s);
        assert_eq!(pixel(&mut s), [255, 0, 0, 255]);
        s.set_geometry(g, Geometry::new(vec![], vec![]));
        assert_eq!(pixel(&mut s), [0, 0, 0, 255]);
        s.set_geometry(g, plane());
        assert_eq!(pixel(&mut s), [255, 0, 0, 255]);
        s.set_mesh(id, g, white).unwrap();
        assert_eq!(pixel(&mut s), [255; 4]);
        for (color, expected) in [(Vec3::Y, [0, 255, 0, 255]), (Vec3::Z, [0, 0, 255, 255])] {
            let mut geo = plane();
            geo.ext = vec![
                VertexExt {
                    color: color.extend(1.).to_array(),
                    ..Default::default()
                };
                4
            ];
            s.set_geometry(g, geo);
            assert_eq!(pixel(&mut s), expected);
        }
        s.material_mut(white).alpha = Alpha::Blend;
        assert_eq!(pixel(&mut s), [0, 0, 255, 255]);
        s.set_geometry(g, Geometry::new(vec![], vec![]));
        assert_eq!(pixel(&mut s), [0, 0, 0, 255]);
        s.set_geometry(g, Geometry::plane(3., 3., 4, 4));
        assert_eq!(pixel(&mut s), [255; 4]);
    }
}

#[test]
fn replace_texture_updates_only_one_layer_and_its_mips() {
    let (target, mut renderer) = Target::new(33, 33, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
    let solid = |color: [u8; 4]| Texture::new(64, 64, color.repeat(64 * 64), true);
    s.add_texture(solid([255; 4]));
    let t = s.add_texture(solid([255, 0, 0, 255]));
    let mut m = Material::basic(Vec3::ONE);
    m.color_map = Some(Map::new(t));
    let id = s.add_material(m);
    s.add_mesh(None, Transform::default(), g, id);
    assert_eq!(center(&mut renderer, &target, &mut s), [255, 0, 0, 255]);
    let mut green = solid([0, 255, 0, 255]);
    s.set_texture(t, green.clone());
    let stats = render(&mut renderer, &target, &mut s, &camera());
    assert_eq!(stats.uploaded_bytes, 64 * 64 * 4);
    assert!(!stats.bundle_recorded);
    assert_eq!(target.pixels().get_pixel(16, 16).0, [0, 255, 0, 255]);
    s.set_texture(t, green.clone());
    assert_eq!(
        render(&mut renderer, &target, &mut s, &camera()).uploaded_bytes,
        0
    );
    green.sampler.wrap_u = Wrap::Clamp;
    s.set_texture(t, green);
    assert!(render(&mut renderer, &target, &mut s, &camera()).bundle_recorded);
    s.set_texture(t, swatch([0, 0, 255, 255]));
    assert_eq!(center(&mut renderer, &target, &mut s), [0, 0, 255, 255]);
}

#[test]
fn replace_texture_reuses_layers_over_64_moves() {
    let (target, mut renderer) = Target::new(33, 33, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::plane(2., 2., 1, 1));
    s.add_texture(swatch([255; 4]));
    s.add_texture(nearest(2, 1, vec![255; 8], false));
    let t = s.add_texture(swatch([255, 0, 0, 255]));
    let mut m = Material::basic(Vec3::ONE);
    m.color_map = Some(Map::new(t));
    let id = s.add_material(m);
    s.add_mesh(None, Transform::default(), g, id);
    render(&mut renderer, &target, &mut s, &camera());
    let mut bytes = [0; 2];
    for i in 0..64 {
        let width = 2 - i % 2;
        let color = if width == 1 {
            [0, 255, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
        s.set_texture(t, nearest(width as u32, 1, color.repeat(width), false));
        let stats = render(&mut renderer, &target, &mut s, &camera());
        assert_eq!(target.pixels().get_pixel(16, 16).0, color);
        if i >= 3 {
            assert_eq!(stats.uploaded_bytes, bytes[i % 2]);
        }
        bytes[i % 2] = stats.uploaded_bytes;
    }
}
