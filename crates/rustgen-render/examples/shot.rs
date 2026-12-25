mod support;
use glam::{DQuat, EulerRot, Vec3};
use rustgen_core::{Geometry, Light, Material, PerspectiveCamera, Scene, Transform, material::hex};

const COLORS: [u32; 8] = [
    0xe6553d, 0xf2b134, 0x4fb286, 0x3d7ea6, 0x8e5ea2, 0xd9d9d9, 0x5c6b73, 0xc06c84,
];
const ROUGH: [f32; 8] = [0.2, 0.35, 0.5, 0.65, 0.8, 0.3, 0.45, 0.6];
const METAL: [f32; 8] = [0., 0., 0.5, 1., 0., 1., 0.5, 0.];
// Literal from scene.js before rounding into its Float32Array.
#[allow(clippy::approx_constant)]
const ANGLE: f64 = 6.2831853;

fn scene_at(n: usize, t: f64) -> (Scene, PerspectiveCamera) {
    let side = (n as f64).cbrt() * 3.;
    let mut scene = Scene::with_capacity(n);
    scene.background = hex(0x101418);
    scene.lights = vec![
        Light::Ambient {
            color: Vec3::ONE,
            intensity: 0.4,
        },
        Light::Directional {
            color: Vec3::ONE,
            intensity: 2.5,
            direction: Vec3::new(3., 5., 2.),
            shadow: None,
        },
    ];
    let geometry = [
        Geometry::cuboid(1., 1., 1.),
        Geometry::sphere(0.6, 16, 12),
        Geometry::cone(0.6, 1.2, 16),
        Geometry::torus(0.5, 0.2, 8, 16),
    ]
    .map(|g| scene.add_geometry(g));
    let materials = std::array::from_fn::<_, 8, _>(|i| {
        scene.add_material(Material {
            roughness: ROUGH[i],
            metalness: METAL[i],
            ..Material::standard(hex(COLORS[i]))
        })
    });
    let mut state = 12345u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(state) / 4294967296.
    };
    for _ in 0..n {
        let position = Vec3::from_array(std::array::from_fn(|_| ((random() - 0.5) * side) as f32));
        let x = (random() * ANGLE) as f32;
        let y = (random() * ANGLE) as f32;
        let speed = (0.5 + random()) as f32;
        let g = geometry[(random() * 4.) as usize];
        let m = materials[(random() * 8.) as usize];
        let dt = t * f64::from(speed);
        let rotation = DQuat::from_euler(
            EulerRot::XYZ,
            f64::from(x) + dt,
            f64::from(y) + dt * 0.7,
            0.,
        )
        .as_quat();
        scene.add_mesh(
            None,
            Transform {
                position,
                rotation,
                ..Default::default()
            },
            g,
            m,
        );
    }
    let mut camera = PerspectiveCamera::new(60., 1280. / 720., 0.1, (side * 3.) as f32);
    let a = t * 0.2;
    camera.position = Vec3::new(
        (a.sin() * side * 0.35) as f32,
        (side * 0.1) as f32,
        (a.cos() * side * 0.35) as f32,
    );
    camera.target = Vec3::ZERO;
    scene.update();
    (scene, camera)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let n = args.next().expect("n").parse().unwrap();
    let t = args.next().expect("t").parse().unwrap();
    let path = args.next().expect("output.png");
    let (target, mut renderer) = support::Target::new(1280, 720, wgpu::TextureFormat::Rgba8Unorm);
    let (scene, camera) = scene_at(n, t);
    let stats = renderer.render(&scene, &camera, &target.view, target.size);
    target.pixels().save(path).unwrap();
    eprintln!("{stats:?}");
}
