use rustgen_core::{Geometry, Vertex, glam::Vec3};

fn check(g: &Geometry, vertices: u32, indices: u32) {
    assert_eq!(g.vertices.len(), vertices as usize);
    assert_eq!(g.indices.len(), indices as usize);
    let [x, y, z, r] = g.sphere;
    let center = Vec3::new(x, y, z);
    let mut farthest = 0.0_f32;
    for v in &g.vertices {
        assert!((Vec3::from_array(v.normal).length() - 1.).abs() < 1e-6);
        assert!(v.uv.iter().all(|x| x.is_finite()));
        farthest = farthest.max(Vec3::from_array(v.position).distance(center));
    }
    assert!((farthest - r).abs() < 1e-6);
    for &tri in g.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| g.vertices[i as usize]);
        let [p, q, r] = [a, b, c].map(|v| Vec3::from_array(v.position));
        let outward = (q - p).cross(r - p);
        for v in [a, b, c] {
            assert!(outward.dot(Vec3::from_array(v.normal)) > 0., "{tri:?}");
        }
    }
}

#[test]
fn generator_counts_normals_and_winding() {
    check(&Geometry::cuboid(1., 2., 3.), 24, 36);
    for (u, v) in [(7, 5), (16, 8), (32, 16)] {
        let grid = (u + 1) * (v + 1);
        check(&Geometry::plane(2., 3., u, v), grid, 6 * u * v);
        check(&Geometry::sphere(2., u, v), grid, 6 * u * (v - 1));
        check(&Geometry::torus(3., 0.5, u, v), grid, 6 * u * v);
        check(
            &Geometry::cylinder(1., 1.5, 2., u, v, true),
            grid,
            6 * u * v,
        );
        let cap = 2 * u + 1;
        check(
            &Geometry::cylinder(1., 1.5, 2., u, v, false),
            grid + 2 * cap,
            6 * u * (v + 1),
        );
        check(
            &Geometry::cylinder(1., 0., 2., u, v, false),
            grid + cap,
            6 * u * v,
        );
        check(&Geometry::cone(1., 2., u), 2 * (u + 1) + cap, 6 * u);
    }
    check(&Geometry::sphere(1., 0, 1), 12, 18);
}

#[test]
fn vertex_order_poles_and_caps() {
    let cube = Geometry::cuboid(2., 4., 6.);
    assert_eq!(cube.vertices[0].position, [1., 2., 3.]);
    assert_eq!(cube.vertices[4].position, [-1., 2., -3.]);
    assert_eq!(&cube.indices[..6], &[0, 2, 1, 2, 3, 1]);
    let ball = Geometry::sphere(1., 4, 2);
    assert_eq!(ball.vertices[0].uv, [0.125, 1.]);
    assert_eq!(ball.vertices[14].uv, [0.875, 0.]);
    assert_eq!(&ball.indices[..6], &[0, 5, 6, 1, 6, 7]);
    let cylinder = Geometry::cylinder(1., 2., 4., 4, 2, false);
    assert_eq!(
        &cylinder.indices[..12],
        &[0, 5, 1, 5, 6, 1, 5, 10, 6, 10, 11, 6]
    );
    assert_eq!(cylinder.vertices[15].uv, [0.5, 0.5]);
    assert_eq!(cylinder.vertices[19].uv, [1., 0.5]);
    assert_eq!(&cylinder.indices[48..51], &[19, 20, 15]);
    assert_eq!(&cylinder.indices[60..63], &[29, 28, 24]);
    let torus = Geometry::torus(3., 1., 5, 7);
    assert_eq!(&torus.indices[..6], &[8, 0, 9, 0, 1, 9]);
}

#[test]
fn sphere_uses_box_center_and_farthest_vertex() {
    let vertices =
        [[0., 3., 1.], [4., 3., 1.], [2., 5., 1.], [2., 3., 1.]].map(|position| Vertex {
            position,
            normal: [0., 0., 1.],
            uv: [0., 0.],
        });
    let g = Geometry::new(vertices.to_vec(), vec![0, 1, 2]);
    assert_eq!(g.sphere, [2., 4., 1., 5.0_f32.sqrt()]);
    assert_eq!(Geometry::new(vec![], vec![]).sphere, [0.; 4]);
    let odd = Geometry::sphere(1., 3, 2);
    assert!((odd.sphere[0] + 0.25).abs() < 1e-6);
    assert!((odd.sphere[3] - 1.3125_f32.sqrt()).abs() < 1e-6);
}
