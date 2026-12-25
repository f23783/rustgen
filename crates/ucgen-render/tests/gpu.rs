#[path = "../examples/support/mod.rs"]
mod support;

use glam::{Quat, Vec3};
use pollster::block_on;
use support::Target;
use ucgen_core::{
    Geometry, Light, Material, PerspectiveCamera, Scene, Shading, Side, Transform, material::hex,
};
use ucgen_render::{FrameStats, Renderer};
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
    });
    assert_eq!(center(&mut s), [0, 0, 64, 255]);
    if let Light::Point { distance, .. } = &mut s.lights[0] {
        *distance = 0.;
    }
    let [r, g, b, a] = center(&mut s);
    assert!(r.abs_diff(151) <= 2, "red {r}");
    assert_eq!([g, b, a], [0, 64, 255]);
}
