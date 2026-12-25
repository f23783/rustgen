use glam::{Vec3, Vec4};
use rustgen_core::{
    CAST, Geometry, Light, Material, RECEIVE, Scene, SceneError, Shadow, ShadowView, Transform,
};

fn views(light: Light) -> Vec<ShadowView> {
    let mut out = Vec::new();
    light.shadow_views(&mut out);
    out
}
fn sun(direction: Vec3, shadow: Shadow) -> Light {
    Light::Directional {
        color: Vec3::ONE,
        intensity: 1.0,
        direction,
        shadow: Some(shadow),
    }
}
fn ndc(v: &ShadowView, p: Vec3) -> Vec3 {
    let c = v.projection * v.view * p.extend(1.0);
    c.truncate() / c.w
}

#[test]
fn directional_view_maps_its_box_to_ndc() {
    // Yukarı yönüne paralel ışık dahil.
    for direction in [Vec3::new(3.0, 5.0, 2.0), Vec3::Y, Vec3::NEG_Y] {
        let center = Vec3::new(4.0, -2.0, 7.0);
        let v = views(sun(direction, Shadow::around(center, 3.0, direction)));
        assert_eq!(v.len(), 1);
        let d = direction.normalize();
        assert!(ndc(&v[0], center).abs_diff_eq(Vec3::new(0.0, 0.0, 0.5), 1e-3));
        assert!(ndc(&v[0], center + d * 3.0).abs_diff_eq(Vec3::ZERO, 1e-3));
        assert!(ndc(&v[0], center - d * 3.0).abs_diff_eq(Vec3::Z, 1e-3));
    }
}

#[test]
fn frustums_agree_with_clip_space() {
    let mut state = 12345u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.0 * 40.0 - 20.0
    };
    let mut all = views(sun(
        Vec3::new(3.0, 5.0, 2.0),
        Shadow {
            half_extent: [6.0, 9.0],
            ..Shadow::around(Vec3::ONE, 8.0, Vec3::new(3.0, 5.0, 2.0))
        },
    ));
    all.extend(views(Light::Point {
        color: Vec3::ONE,
        intensity: 1.0,
        position: Vec3::new(1.0, 2.0, 3.0),
        distance: 15.0,
        decay: 2.0,
        shadow: Some(Shadow::default()),
    }));
    assert_eq!(all.len(), 7);
    let mut inside = [0; 7];
    for _ in 0..20_000 {
        let p = Vec3::new(random(), random(), random());
        for (v, n) in all.iter().zip(&mut inside) {
            let c = v.projection * v.view * p.extend(1.0);
            // Sınıra yuvarlama payı kadar yakın noktalar sayılmaz.
            let edge = [c.w - c.x.abs(), c.w - c.y.abs(), c.z, c.w - c.z];
            if edge.iter().any(|e| e.abs() < 1e-3) {
                continue;
            }
            let clip = edge.iter().all(|&e| e > 0.0);
            assert_eq!(v.frustum.intersects_sphere(p, 0.0), clip, "{p}");
            *n += clip as u32;
        }
    }
    assert!(inside.iter().all(|&n| n > 50), "{inside:?}");
}

#[test]
fn point_faces_cover_every_direction_once() {
    let position = Vec3::new(1e4, -5.0, 2.0);
    let faces = views(Light::Point {
        color: Vec3::ONE,
        intensity: 1.0,
        position,
        distance: 0.0,
        decay: 2.0,
        shadow: Some(Shadow::default()),
    });
    // three.js r188 _cubeDirectionsWebGPU
    let axes = [
        Vec3::NEG_X,
        Vec3::X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ];
    for (face, axis) in faces.iter().zip(axes) {
        assert!((-face.view.row(2).truncate()).abs_diff_eq(axis, 1e-6));
        assert_eq!(
            faces
                .iter()
                .filter(|f| f.frustum.intersects_sphere(position + axis * 9.0, 0.0))
                .count(),
            1
        );
        // three.js: dp = far/(far-near) - near*far/((far-near)*uzaklık)
        let z = (face.projection * Vec4::new(0.0, 0.0, -9.0, 1.0)).z / 9.0;
        let expected = 500.0 / 499.5 - 0.5 * 500.0 / (499.5 * 9.0);
        assert!((z - expected).abs() < 1e-5);
    }
}

#[test]
fn flags_follow_nodes_and_bump_structure() {
    let mut s = Scene::new();
    let g = s.add_geometry(Geometry::cuboid(1.0, 1.0, 1.0));
    let m = s.add_material(Material::standard(Vec3::ONE));
    let ids: Vec<_> = (0..3)
        .map(|_| s.add_mesh(None, Transform::default(), g, m))
        .collect();
    assert!(s.mesh_refs().iter().all(|r| r.flags == 0));
    let v = s.structure_version();
    s.set_shadow(ids[2], true, true).unwrap();
    s.set_shadow(ids[1], false, true).unwrap();
    assert_eq!(s.structure_version(), v + 2);
    s.set_shadow(ids[1], false, true).unwrap();
    assert_eq!(s.structure_version(), v + 2);
    s.remove(ids[0]).unwrap();
    let flags: Vec<_> = s.mesh_refs().iter().map(|r| r.flags).collect();
    assert_eq!(flags, [RECEIVE, CAST | RECEIVE]);
    assert_eq!(s.set_shadow(ids[0], true, true), Err(SceneError::StaleNode));
}
