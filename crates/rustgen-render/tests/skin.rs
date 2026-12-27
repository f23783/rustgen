#[path = "../examples/support/mod.rs"]
mod support;

use glam::{Affine3A, Quat, Vec3};
use pollster::block_on;
use rustgen_core::*;
use rustgen_render::{Clustering, FrameStats, Renderer};
use support::Target;
use wgpu::TextureFormat::Rgba8Unorm;

fn draw(t: &Target, r: &mut Renderer, s: &mut Scene) -> FrameStats {
    let mut camera = PerspectiveCamera::new(60., 1., 0.1, 100.);
    camera.position = Vec3::Z * 5.;
    camera.target = Vec3::ZERO;
    s.update();
    r.render(s, &camera, &t.view, t.size)
}

fn single(joint: Option<NodeId>) -> Skin {
    Skin {
        joints: vec![joint],
        inverse_bind: vec![Affine3A::IDENTITY],
    }
}

fn quad() -> Geometry {
    let mut g = Geometry::plane(1., 1., 1, 1);
    g.skin = vec![
        VertexSkin {
            joints: [0; 4],
            weights: [1., 0., 0., 0.]
        };
        4
    ];
    g
}

fn strip(cpu: bool, alpha: Alpha, shadows: bool) -> Scene {
    let mut s = Scene::new();
    let direction = Vec3::new(1., 0.6, 1.).normalize();
    let shadow = Shadow {
        map_size: 128,
        ..Shadow::around(Vec3::ZERO, 5., direction)
    };
    s.lights.push(Light::Directional {
        direction,
        color: Vec3::ONE,
        intensity: 2.,
        shadow: shadows.then_some(shadow),
    });
    if shadows {
        s.lights.push(Light::Point {
            position: Vec3::new(-3., 1., 4.),
            color: Vec3::ONE,
            intensity: 30.,
            distance: 12.,
            decay: 2.,
            shadow: Some(Shadow {
                near: 0.1,
                ..shadow
            }),
        });
        let floor = s.add_geometry(Geometry::plane(8., 8., 1, 1));
        let m = s.add_material(Material::standard(Vec3::splat(0.7)));
        let receiver = s.add_mesh(None, Transform::at(-Vec3::Z), floor, m);
        s.set_shadow(receiver, false, true).unwrap();
    }
    let mut material = Material::standard(Vec3::new(0.8, 0.25, 0.15));
    material.side = Side::Double;
    material.alpha = alpha;
    if alpha != Alpha::Opaque {
        material.normal_map = Some(Map::new(s.add_texture(Texture::new(
            1,
            1,
            [190, 155, 220, 255],
            false,
        ))));
        material.opacity = 0.7;
    }
    if matches!(alpha, Alpha::Mask(_)) {
        let id = s.add_texture(Texture::new(
            2,
            1,
            [255, 255, 255, 0, 255, 255, 255, 255],
            true,
        ));
        material.color_map = Some(Map {
            uv_set: 1,
            ..Map::new(id)
        });
    }
    let m = s.add_material(material);
    let mut g = Geometry::plane(3., 1.5, 16, 1);
    let pivot = Vec3::X * 0.25;
    let inv = Affine3A::from_translation(-pivot);
    let rotation = Quat::from_rotation_y(0.95) * Quat::from_rotation_z(0.35);
    let scale = Vec3::new(1., 1.2, 0.75);
    let b = s.add_group(
        None,
        Transform {
            position: pivot,
            rotation,
            scale,
        },
    );
    let a = s.add_group(None, Transform::default());
    let skin = s.add_skin(Skin {
        joints: vec![Some(a), Some(b)],
        inverse_bind: vec![Affine3A::IDENTITY, inv],
    });
    let bend = Affine3A::from_scale_rotation_translation(scale, rotation, pivot) * inv;
    for v in &mut g.vertices {
        let w = ((v.uv[0] - 0.25) * 2.).clamp(0., 1.);
        let mut tangent = Vec3::X;
        if cpu {
            let p = Vec3::from(v.position);
            v.position = (p * (1. - w) + bend.transform_point3(p) * w).to_array();
            let deform = |n: Vec3| (n * (1. - w) + bend.transform_vector3(n) * w).normalize();
            v.normal = deform(Vec3::Z).to_array();
            tangent = deform(tangent);
        } else {
            g.skin.push(VertexSkin {
                joints: [0, 1, 0, 0],
                weights: [1. - w, w, 0., 0.],
            });
        }
        g.ext.push(VertexExt {
            tangent: tangent.extend(1.).to_array(),
            uv1: v.uv,
            ..Default::default()
        });
    }
    let geometry = s.add_geometry(g);
    let mesh = s.add_mesh(None, Transform::default(), geometry, m);
    if !cpu {
        s.transform_mut(mesh).position.x = 100.;
        s.set_mesh_skin(mesh, Some(skin)).unwrap();
    }
    s.set_shadow(mesh, true, false).unwrap();
    s
}

fn compare(alpha: Alpha, shadows: bool) {
    let (t, mut r) = Target::new(128, 128, Rgba8Unorm);
    let mut gpu = strip(false, alpha, shadows);
    let stats = draw(&t, &mut r, &mut gpu);
    assert_eq!(stats.shadow_views, if shadows { 7 } else { 0 });
    let actual = t.pixels();
    assert!(actual.pixels().any(|p| p[0].saturating_sub(p[1]) > 10));
    draw(&t, &mut r, &mut strip(true, alpha, shadows));
    let expected = t.pixels();
    let max = actual
        .iter()
        .zip(expected.iter())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert_eq!(max, 0, "max channel error");
}

#[test]
fn standard_strip() {
    compare(Alpha::Opaque, false);
}
#[test]
fn directional_and_point_shadow() {
    compare(Alpha::Opaque, true);
}
#[test]
fn normal_mapped_blend_and_masked_shadow() {
    compare(Alpha::Blend, false);
    compare(Alpha::Mask(0.4), true);
}

#[test]
fn instances_reuse_bundle_and_cull_by_pose() {
    let (t, mut r) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(quad());
    let m = s.add_material(Material::basic(Vec3::ONE));
    let mut bones = Vec::new();
    for i in 0..50 {
        let bone = s.add_group(None, Transform::at(Vec3::X * (i as f32 / 20. - 1.)));
        let skin = s.add_skin(single(Some(bone)));
        let mesh = s.add_mesh(None, Transform::at(Vec3::X * 100.), g, m);
        s.set_mesh_skin(mesh, Some(skin)).unwrap();
        bones.push(bone);
    }
    assert_eq!(draw(&t, &mut r, &mut s).draw_calls, 1);
    assert_eq!(block_on(r.read_visible_count()), 50);
    assert_eq!(draw(&t, &mut r, &mut s).uploaded_bytes, 0);
    s.transform_mut(bones[17]).position.y = 100.;
    let stats = draw(&t, &mut r, &mut s);
    assert!(!stats.bundle_recorded);
    assert_eq!(stats.uploaded_bytes, 48);
    assert_eq!(block_on(r.read_visible_count()), 49);
}

#[test]
fn rebind_deleted_and_empty_skin() {
    let (t, mut r) = Target::new(64, 64, Rgba8Unorm);
    for alpha in [Alpha::Opaque, Alpha::Blend] {
        let mut s = Scene::new();
        let g = s.add_geometry(quad());
        let m = s.add_material(Material {
            alpha,
            ..Material::basic(Vec3::X)
        });
        let off = Transform::at(Vec3::X * 50.);
        let a = s.add_group(None, off);
        let b = s.add_group(None, Transform::default());
        let mesh = s.add_mesh(None, off, g, m);
        let id = s.add_skin(single(Some(a)));
        s.set_mesh_skin(mesh, Some(id)).unwrap();
        let mut visible = |s: &mut Scene| {
            draw(&t, &mut r, s);
            block_on(r.read_visible_count())
        };
        assert_eq!(visible(&mut s), 0);
        s.set_skin(id, single(Some(b)));
        assert_eq!(visible(&mut s), 1);
        s.set_parent(b, Some(a)).unwrap();
        assert_eq!(visible(&mut s), 0);
        s.remove(b).unwrap();
        s.add_group(None, off);
        assert_eq!(visible(&mut s), 1);
        s.set_skin(
            id,
            Skin {
                joints: vec![None],
                inverse_bind: vec![Affine3A::from_translation(off.position)],
            },
        );
        assert_eq!(visible(&mut s), 0);
        s.set_skin(
            id,
            Skin {
                joints: vec![],
                inverse_bind: vec![],
            },
        );
        assert_eq!(visible(&mut s), 1);
        s.set_mesh_skin(mesh, None).unwrap();
        assert_eq!(visible(&mut s), 0);
    }
}

#[test]
fn shared_material_with_and_without_clusters() {
    let (t, mut r) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(quad());
    let plain = s.add_geometry(Geometry::plane(1., 1., 1, 1));
    let m = s.add_material(Material::basic(Vec3::X));
    let bone = s.add_group(None, Transform::at(Vec3::X));
    let skin = s.add_skin(single(Some(bone)));
    let a = s.add_mesh(None, Transform::default(), g, m);
    s.set_mesh_skin(a, Some(skin)).unwrap();
    s.add_mesh(None, Transform::at(-Vec3::X), g, m);
    let b = s.add_mesh(None, Transform::at(Vec3::Y * 1.5), plain, m);
    s.set_mesh_skin(b, Some(skin)).unwrap();
    for (mode, calls) in [(Clustering::Never, 3), (Clustering::Always, 2)] {
        r.set_clustering(mode);
        assert_eq!(draw(&t, &mut r, &mut s).draw_calls, calls);
        assert_eq!(block_on(r.read_visible_count()), 3);
        let pixels = t.pixels();
        for (x, y) in [(21, 32), (43, 32), (32, 15)] {
            assert!(pixels.get_pixel(x, y)[0] > 240);
        }
        assert_eq!(pixels.get_pixel(32, 32)[0], 0);
    }
}

#[test]
fn transparent_order_follows_pose_and_geometry_replacement() {
    let (t, mut r) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let mut source = quad();
    for vertex in &mut source.vertices {
        vertex.position[0] += 25.;
    }
    let mut displaced = Geometry::new(source.vertices, source.indices);
    displaced.skin = source.skin;
    let g = s.add_geometry(displaced);
    let plane = s.add_geometry(Geometry::plane(1., 1., 1, 1));
    let mut layer = |color| {
        s.add_material(Material {
            alpha: Alpha::Blend,
            opacity: 0.5,
            ..Material::basic(color)
        })
    };
    let red = layer(Vec3::X);
    let blue = layer(Vec3::Z);
    let bone = s.add_group(None, Transform::at(Vec3::new(-25., 0., 1.)));
    let id = s.add_skin(single(Some(bone)));
    let mesh = s.add_mesh(None, Transform::at(-Vec3::Z), g, red);
    s.set_mesh_skin(mesh, Some(id)).unwrap();
    s.add_mesh(None, Transform::default(), plane, blue);
    draw(&t, &mut r, &mut s);
    assert_eq!(block_on(r.read_visible_count()), 2);
    let center = t.pixels().get_pixel(32, 32).0;
    assert!(center[0] > center[2]);
    s.transform_mut(bone).position.z = -1.;
    draw(&t, &mut r, &mut s);
    let center = t.pixels().get_pixel(32, 32).0;
    assert!(center[0] < center[2]);
    s.material_mut(red).alpha = Alpha::Opaque;
    draw(&t, &mut r, &mut s);
    assert_eq!(block_on(r.read_visible_count()), 2);
    s.set_geometry(g, quad());
    draw(&t, &mut r, &mut s);
    assert_eq!(block_on(r.read_visible_count()), 1);
    s.set_geometry(g, Geometry::plane(1., 1., 1, 1));
    draw(&t, &mut r, &mut s);
    assert_eq!(block_on(r.read_visible_count()), 2);
}
