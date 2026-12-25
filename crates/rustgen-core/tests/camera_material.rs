use rustgen_core::material::hex;
use rustgen_core::{
    Geometry, Material, MeshRef, PerspectiveCamera, Scene, Shading, Side, Vertex, World,
    glam::{Mat4, Vec3},
};

#[test]
fn view_projection_webgpu_and_spheres() {
    let mut camera = PerspectiveCamera::new(90., 2., 1., 100.);
    assert_eq!(camera.view(), Mat4::IDENTITY);
    camera.position = Vec3::new(5., 2., 3.);
    camera.target = Vec3::new(0., 2., 3.);
    let m = camera.view_projection();
    for (d, depth) in [(1., 0.), (100., 1.)] {
        let clip = m * (camera.position - Vec3::X * d).extend(1.);
        assert!((clip.w - d).abs() < 1e-5);
        assert!((clip.z / clip.w - depth).abs() < 1e-5);
        assert!(clip.x.abs() < 1e-5 && clip.y.abs() < 1e-5);
    }
    let f = camera.frustum();
    for p in f.0 {
        assert!((p.truncate().length() - 1.).abs() < 1e-6);
    }
    let hit = |x, y, z, r| f.intersects_sphere(camera.position + Vec3::new(x, y, z), r);
    assert!(hit(-5., 0., 0., 0.));
    assert!(!hit(1., 0., 0., 1.));
    assert!(hit(-0.5, 0., 0., 0.5));
    assert!(!hit(-0.5, 0., 0., 0.4));
    assert!(hit(-101., 0., 0., 1.));
    assert!(!hit(-101., 0., 0., 0.9));
    for sign in [-1., 1.] {
        assert!(!hit(-5., 5.5 * sign, 0., 0.1));
        assert!(hit(-5., 5.5 * sign, 0., 0.5));
        assert!(!hit(-5., 0., 10.5 * sign, 0.1));
        assert!(hit(-5., 0., 10.5 * sign, 0.5));
    }
}

#[test]
fn look_at_degenerate_directions() {
    let mut camera = PerspectiveCamera::new(60., 1., 0.01, 1e6);
    camera.target = camera.position;
    assert_eq!(camera.view(), Mat4::IDENTITY);
    for up in [Vec3::Y, Vec3::Z] {
        camera.up = up;
        camera.target = up;
        assert!(camera.view().is_finite());
        assert!(camera.frustum().0.iter().all(|p| p.is_finite()));
    }
}

#[test]
fn material_defaults_srgb_versions_and_layouts() {
    assert_eq!(size_of::<World>(), 48);
    assert_eq!(size_of::<Vertex>(), 32);
    assert_eq!(size_of::<MeshRef>(), 16);
    assert_eq!(hex(0xff0000), Vec3::X);
    assert_eq!(hex(0xffffff), Vec3::ONE);
    assert!(hex(0x0a0b80).abs_diff_eq(Vec3::new(0.00303527, 0.00334654, 0.2158605), 1e-7));
    let mut scene = Scene::new();
    let version = scene.structure_version();
    let g = scene.add_geometry(Geometry::plane(1., 1., 1, 1));
    assert_eq!(scene.geometries()[g.0 as usize].vertices.len(), 4);
    assert_eq!(scene.structure_version(), version + 1);
    let v = scene.material_version();
    let id = scene.add_material(Material::standard(Vec3::X));
    assert_eq!(scene.material_version(), v + 1);
    let m = &scene.materials()[id.0 as usize];
    assert_eq!(
        (m.shading, m.side, m.emissive),
        (Shading::Standard, Side::Front, Vec3::ZERO)
    );
    assert_eq!((m.roughness, m.metalness), (1., 0.));
    *scene.material_mut(id) = Material::basic(Vec3::Y);
    assert_eq!(scene.materials()[id.0 as usize].shading, Shading::Basic);
    assert_eq!(scene.material_version(), v + 2);
}

#[test]
fn texture_and_geometry_versions_are_independent() {
    use rustgen_core::{Map, Texture, Transform};
    let mut s = Scene::new();
    let tex = s.add_texture(Texture::new(2, 1, vec![255u8; 8], true));
    assert_eq!((s.texture_version(), s.structure_version()), (1, 0));
    let g = s.add_geometry(Geometry::cuboid(1., 1., 1.));
    let m = s.add_material(Material {
        color_map: Some(Map::new(tex)),
        ..Material::standard(Vec3::ONE)
    });
    let (geometry, texture) = (s.geometry_version(), s.texture_version());
    s.add_mesh(None, Transform::default(), g, m);
    // Düğüm eklemek geometri ve doku sürümünü değiştirmez: çizici onları yeniden yüklemez.
    assert_eq!(
        (s.geometry_version(), s.texture_version()),
        (geometry, texture)
    );
    assert_eq!(s.materials()[0].maps()[0].unwrap().texture, tex);
    assert_eq!(size_of::<rustgen_core::VertexExt>(), 40);
}

#[test]
#[should_panic(expected = "rgba uzunluğu")]
fn texture_rejects_wrong_length() {
    rustgen_core::Texture::new(2, 2, vec![0u8; 15], false);
}
