#[path = "../examples/support/mod.rs"]
mod support;

use ::glam::{Affine3A, Vec3, Vec4};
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

fn bake(mut g: Geometry, weights: &[f32]) -> Geometry {
    let m = g.morph.take().unwrap();
    for (i, v) in g.vertices.iter_mut().enumerate() {
        let (p, n, c) = m.displace(i, weights);
        v.position = (Vec3::from(v.position) + p).to_array();
        v.normal = (Vec3::from(v.normal) + n).to_array();
        if let Some(e) = g.ext.get_mut(i) {
            e.color = (Vec4::from(e.color) + c).to_array();
        }
    }
    let mut baked = Geometry::new(g.vertices, g.indices);
    baked.ext = g.ext;
    baked.skin = g.skin;
    baked
}

fn shape(count: usize, sparse: bool, channels: u32) -> Geometry {
    let mut g = Geometry::plane(2., 2., 4, 4);
    let mut targets = Vec::new();
    for t in 0..count {
        let mut target = MorphTarget::default();
        for i in 0..g.vertices.len() {
            let k = if sparse && (i + t) % 5 != 0 {
                0.
            } else {
                ((i + t) % 4 + 1) as f32 / 64.
            };
            if channels & 1 != 0 {
                target.position.push([k, k * 0.5, -k]);
            }
            if channels & 2 != 0 {
                target.normal.push([-k, k * 2., 0.]);
            }
            if channels & 4 != 0 {
                target.color.push([-k * 2., -k, 0., -k]);
            }
        }
        targets.push(target);
    }
    g.set_morph(&targets);
    g
}

fn compare(
    t: &Target,
    r: &mut Renderer,
    mut g: Geometry,
    weights: &[f32],
    alpha: Alpha,
    skin: bool,
    shadow: bool,
) {
    let mut s = Scene::new();
    let direction = Vec3::new(1., 0.6, 1.).normalize();
    let map = Shadow {
        map_size: 128,
        ..Shadow::around(Vec3::ZERO, 5., direction)
    };
    s.lights.push(Light::Directional {
        direction,
        color: Vec3::ONE,
        intensity: 2.,
        shadow: shadow.then_some(map),
    });
    if shadow {
        s.lights.push(Light::Point {
            position: Vec3::new(-3., 1., 4.),
            color: Vec3::ONE,
            intensity: 30.,
            distance: 12.,
            decay: 2.,
            shadow: Some(Shadow { near: 0.1, ..map }),
        });
    }
    let floor = s.add_geometry(Geometry::plane(8., 8., 1, 1));
    if shadow {
        let white = s.add_material(Material::standard(Vec3::splat(0.7)));
        let receiver = s.add_mesh(None, Transform::at(-Vec3::Z), floor, white);
        s.set_shadow(receiver, false, true).unwrap();
    }
    let mut material = Material::standard(Vec3::new(0.8, 0.3, 0.2));
    material.side = Side::Double;
    material.alpha = alpha;
    material.vertex_colors = !g.ext.is_empty();
    if alpha != Alpha::Opaque {
        material.opacity = 0.7;
        material.normal_map = Some(Map::new(s.add_texture(Texture::new(
            1,
            1,
            [190, 155, 220, 255],
            false,
        ))));
        g.ext.resize(g.vertices.len(), VertexExt::default());
        for (e, v) in g.ext.iter_mut().zip(&g.vertices) {
            e.tangent = [1., 0., 0., 1.];
            e.uv1 = v.uv;
        }
    }
    if matches!(alpha, Alpha::Mask(_)) {
        let tex = s.add_texture(Texture::new(
            2,
            1,
            [255, 255, 255, 0, 255, 255, 255, 255],
            true,
        ));
        material.color_map = Some(Map {
            uv_set: 1,
            ..Map::new(tex)
        });
    }
    if skin {
        g.skin = vec![
            VertexSkin {
                joints: [0; 4],
                weights: [1., 0., 0., 0.]
            };
            g.vertices.len()
        ];
    }
    let m = s.add_material(material);
    let baked = bake(g.clone(), weights);
    let id = s.add_geometry(g);
    let node = s.add_mesh(None, Transform::default(), id, m);
    if skin {
        let bone = s.add_group(
            None,
            Transform {
                scale: Vec3::new(1.4, 0.8, 1.),
                ..Default::default()
            },
        );
        let skeleton = s.add_skin(Skin {
            joints: vec![Some(bone)],
            inverse_bind: vec![Affine3A::IDENTITY],
        });
        s.set_mesh_skin(node, Some(skeleton)).unwrap();
    }
    s.set_shadow(node, true, false).unwrap();
    draw(t, r, &mut s);
    let base = t.pixels();
    s.set_morph_weights(node, 0, weights).unwrap();
    assert_eq!(s.morph_weights(node), weights);
    let stats = draw(t, r, &mut s);
    let actual = t.pixels();
    let morph = s.geometries()[id.0 as usize].morph.as_ref().unwrap();
    assert_eq!(
        stats.uploaded_bytes,
        (5 + morph.words() + morph.targets()) as u64 * 4
    );
    let still = draw(t, r, &mut s);
    assert_eq!(
        (
            still.uploaded_bytes,
            still.shadow_views,
            still.bundle_recorded
        ),
        (0, 0, false)
    );
    s.set_geometry(id, baked);
    draw(t, r, &mut s);
    let expected = t.pixels();
    assert!(base != expected);
    let errors = actual
        .iter()
        .zip(expected.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        errors,
        0,
        "different channels, alpha={alpha:?}, skin={skin}, weights={}",
        weights.len()
    );
    assert_eq!(stats.shadow_views, if shadow { 7 } else { 0 });
    assert!(!stats.bundle_recorded);
}

#[test]
fn sparse_and_dense_match_cpu() {
    let (t, mut r) = Target::new(96, 96, Rgba8Unorm);
    for n in [1, 3, 32, 33, 70] {
        for sparse in [false, true] {
            let mut weights: Vec<_> = (0..n)
                .map(|i| match i % 4 {
                    0 => 1.5,
                    1 => -0.75,
                    2 => 0.,
                    _ => -0.5,
                })
                .collect();
            weights[n - 1] = 2.;
            compare(
                &t,
                &mut r,
                shape(n, sparse, 3),
                &weights,
                Alpha::Opaque,
                false,
                false,
            );
        }
    }
}

#[test]
fn attributes_skin_and_shadows() {
    let (t, mut r) = Target::new(96, 96, Rgba8Unorm);
    for channels in [1, 2, 4] {
        compare(
            &t,
            &mut r,
            shape(3, true, channels),
            &[2., -1.],
            Alpha::Opaque,
            false,
            false,
        );
    }
    for skin in [false, true] {
        for alpha in [Alpha::Opaque, Alpha::Mask(0.4), Alpha::Blend] {
            compare(
                &t,
                &mut r,
                shape(3, false, 7),
                &[2., 0., -0.5, 3.],
                alpha,
                skin,
                true,
            );
        }
    }
}

fn shift(n: usize) -> Geometry {
    let mut g = Geometry::plane(1., 1., 1, 1);
    let mut targets: Vec<_> = (0..n).map(|_| MorphTarget::default()).collect();
    targets[n - 1].position = vec![[1., 0., 0.]; 4];
    g.set_morph(&targets);
    g
}

#[test]
fn instances_and_incremental_updates() {
    let (t, mut r) = Target::new(128, 128, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(shift(1));
    let m = s.add_material(Material::basic(Vec3::X));
    let nodes: Vec<_> = (0..50)
        .map(|i| {
            let node = s.add_mesh(None, Transform::default(), g, m);
            s.set_morph_weights(node, 0, &[i as f32 / 16. - 1.5])
                .unwrap();
            node
        })
        .collect();
    assert_eq!(draw(&t, &mut r, &mut s).draw_calls, 1);
    assert_eq!(block_on(r.read_visible_count()), 50);
    let pixels = t.pixels();
    for x in [25, 64, 103] {
        assert!(pixels.get_pixel(x, 64)[0] > 240);
    }
    assert_eq!(draw(&t, &mut r, &mut s).uploaded_bytes, 0);
    s.set_morph_weights(nodes[3], 0, &[1.]).unwrap();
    let one = draw(&t, &mut r, &mut s);
    assert!(!one.bundle_recorded);
    assert!((4..=48).contains(&one.uploaded_bytes));
    for &node in &nodes[4..24] {
        s.set_morph_weights(node, 0, &[2.]).unwrap();
    }
    let many = draw(&t, &mut r, &mut s);
    assert!(!many.bundle_recorded);
    assert_eq!(many.uploaded_bytes, 20 * one.uploaded_bytes);
    assert_eq!(draw(&t, &mut r, &mut s).uploaded_bytes, 0);
    r.set_clustering(Clustering::Always);
    for x in [1., 2.] {
        let plain = s.add_geometry(Geometry::plane(1., 1., 1, 1));
        s.add_mesh(None, Transform::at(Vec3::Y * x), plain, m);
    }
    assert_eq!(draw(&t, &mut r, &mut s).draw_calls, 2);
    assert_eq!(block_on(r.read_visible_count()), 52);
}

#[test]
fn reach_and_skipped_versions() {
    let (t, mut r) = Target::new(64, 64, Rgba8Unorm);
    let (other, mut late) = Target::new(64, 64, Rgba8Unorm);
    for alpha in [Alpha::Opaque, Alpha::Blend] {
        for skin in [false, true] {
            let mut s = Scene::new();
            let mut shape = shift(1);
            if skin {
                shape.skin = vec![
                    VertexSkin {
                        joints: [0; 4],
                        weights: [1., 0., 0., 0.]
                    };
                    4
                ];
            }
            let g = s.add_geometry(shape);
            let m = s.add_material(Material {
                alpha,
                ..Material::basic(Vec3::X)
            });
            let mut add = |x| {
                let transform = Transform {
                    scale: Vec3::splat(2.),
                    ..Transform::at(Vec3::X * x)
                };
                let node = s.add_mesh(None, transform, g, m);
                if skin {
                    let bone = s.add_group(None, transform);
                    let id = s.add_skin(Skin {
                        joints: vec![Some(bone)],
                        inverse_bind: vec![Affine3A::IDENTITY],
                    });
                    s.set_mesh_skin(node, Some(id)).unwrap();
                }
                node
            };
            let a = add(20.);
            let b = add(100.);
            draw(&t, &mut r, &mut s);
            draw(&other, &mut late, &mut s);
            assert_eq!(block_on(r.read_visible_count()), 0);
            s.set_morph_weights(a, 0, &[-10.]).unwrap();
            let stats = draw(&t, &mut r, &mut s);
            assert!(!stats.bundle_recorded);
            assert_eq!(block_on(r.read_visible_count()), 1);
            assert!(t.pixels().get_pixel(32, 32)[0] > 240);
            s.set_morph_weights(b, 0, &[-10.]).unwrap();
            draw(&t, &mut r, &mut s);
            draw(&other, &mut late, &mut s);
            assert_eq!(block_on(late.read_visible_count()), 1);
            assert_eq!(other.pixels(), t.pixels());
            s.set_morph_weights(a, 0, &[0.]).unwrap();
            draw(&t, &mut r, &mut s);
            assert_eq!(block_on(r.read_visible_count()), 0);
        }
    }
}

#[test]
fn replacement_and_compaction() {
    let (t, mut r) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(shift(1));
    let plain = s.add_geometry(Geometry::plane(1., 1., 1, 1));
    let m = s.add_material(Material::basic(Vec3::X));
    let removed = s.add_mesh(None, Transform::at(Vec3::Y * 2.), g, m);
    let a = s.add_mesh(None, Transform::at(Vec3::X * 10.), g, m);
    let mut check = |s: &mut Scene, visible: bool| {
        draw(&t, &mut r, s);
        assert_eq!(t.pixels().get_pixel(32, 32)[0] > 240, visible);
    };
    check(&mut s, false);
    s.set_morph_weights(removed, 0, &[1.]).unwrap();
    s.set_morph_weights(a, 0, &[-10.]).unwrap();
    s.remove(removed).unwrap();
    check(&mut s, true);
    s.set_geometry(g, shift(33));
    check(&mut s, false);
    s.set_morph_weights(a, 32, &[-10.]).unwrap();
    check(&mut s, true);
    s.set_mesh(a, plain, m).unwrap();
    check(&mut s, false);
    s.set_mesh(a, g, m).unwrap();
    s.set_morph_weights(a, 32, &[-10.]).unwrap();
    check(&mut s, true);
    check(&mut Scene::new(), false);
    check(&mut s, true);
    s.set_geometry(g, Geometry::plane(1., 1., 1, 1));
    check(&mut s, false);
}

#[test]
fn reach_in_shadow_views() {
    let (t, mut r) = Target::new(96, 96, Rgba8Unorm);
    r.set_clustering(Clustering::Always);
    for skin in [false, true] {
        let mut plane = Geometry::plane(2., 2., 1, 1);
        for v in &mut plane.vertices {
            v.position[0] += 20.;
        }
        let mut g = Geometry::new(plane.vertices, plane.indices);
        g.set_morph(&[MorphTarget {
            position: vec![[-20., 0., 0.]; 4],
            ..Default::default()
        }]);
        compare(&t, &mut r, g, &[1.], Alpha::Opaque, skin, true);
    }
}

#[test]
fn blend_only_changes_visibility_of_dirty_slots() {
    let (t, mut r) = Target::new(64, 64, Rgba8Unorm);
    let mut s = Scene::new();
    let g = s.add_geometry(shift(1));
    let m = s.add_material(Material {
        alpha: Alpha::Blend,
        ..Material::basic(Vec3::X)
    });
    let nodes: Vec<_> = (0..50)
        .map(|_| s.add_mesh(None, Transform::at(Vec3::X * 10.), g, m))
        .collect();
    for side in [Side::Front, Side::Double] {
        s.material_mut(m).side = side;
        assert_eq!(draw(&t, &mut r, &mut s).draw_calls, 0);
        s.set_morph_weights(nodes[12], 0, &[-10.]).unwrap();
        let stats = draw(&t, &mut r, &mut s);
        assert_eq!(stats.draw_calls, if side == Side::Double { 2 } else { 1 });
        assert!(stats.uploaded_bytes <= 40);
        assert_eq!(block_on(r.read_visible_count()), 1);
        assert!(t.pixels().get_pixel(32, 32)[0] > 240);
        s.set_morph_weights(nodes[12], 0, &[-9.]).unwrap();
        let stats = draw(&t, &mut r, &mut s);
        assert_eq!(stats.uploaded_bytes, 28);
        assert_eq!(t.pixels().get_pixel(32, 32)[0], 0);
        s.set_morph_weights(nodes[12], 0, &[0.]).unwrap();
        assert_eq!(draw(&t, &mut r, &mut s).draw_calls, 0);
    }
}

#[path = "../src/shaders.rs"]
mod shaders;

#[test]
fn unchanged_sources_without_morph() {
    let common = concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/common.wgsl")
    );
    let vertex = [common, include_str!("../src/shaders/cluster.wgsl")].concat();
    let skin = include_str!("../src/shaders/skin.wgsl");
    let cull = [common, include_str!("../src/shaders/cull.wgsl")].concat();
    assert_eq!(
        shaders::pose(false),
        [common, include_str!("../src/shaders/pose.wgsl")].concat()
    );
    assert_eq!(shaders::cull(false, false), cull);
    assert_eq!(shaders::cull(true, false), cull.replace("// @skin ", ""));
    for skinned in [false, true] {
        let mut cast = vertex.clone() + include_str!("../src/shaders/cast.wgsl");
        if skinned {
            cast = cast + skin + include_str!("../src/shaders/skin_cast.wgsl");
        }
        assert_eq!(shaders::cast(skinned, false), cast);
        for shadows in [false, true] {
            for environment in [false, true] {
                let mut draw = vertex.clone() + include_str!("../src/shaders/draw.wgsl");
                if shadows {
                    draw = draw.replace("// @shadow ", "")
                        + include_str!("../src/shaders/receive.wgsl");
                }
                if environment {
                    draw = draw.replace("// @environment ", "")
                        + include_str!("../src/shaders/environment.wgsl");
                }
                if skinned {
                    draw = draw + skin + include_str!("../src/shaders/skin_draw.wgsl");
                }
                assert_eq!(shaders::draw(shadows, environment, skinned, false), draw);
            }
        }
    }
}

/// Gölge düşürmeyen morph'un ağırlık tamponu büyüyünce gölge elemesi eski tamponu bağlı tutmaz.
#[test]
fn weights_grow_beside_an_unrelated_caster() {
    let (t, mut r) = Target::new(32, 32, Rgba8Unorm);
    let mut s = Scene::new();
    let direction = Vec3::new(1., 1., 2.).normalize();
    s.lights.push(Light::Directional {
        direction,
        color: Vec3::ONE,
        intensity: 1.,
        shadow: Some(Shadow::around(Vec3::ZERO, 4., direction)),
    });
    let m = s.add_material(Material::standard(Vec3::ONE));
    let plain = s.add_geometry(Geometry::plane(1., 1., 1, 1));
    let caster = s.add_mesh(None, Transform::default(), plain, m);
    s.set_shadow(caster, true, true).unwrap();
    let g = s.add_geometry(shift(1));
    s.add_mesh(None, Transform::at(Vec3::Z), g, m);
    draw(&t, &mut r, &mut s);
    s.set_geometry(g, shift(33));
    assert_eq!(draw(&t, &mut r, &mut s).shadow_views, 1);
}
