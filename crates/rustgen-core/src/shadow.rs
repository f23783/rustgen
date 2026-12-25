use crate::{Frustum, Light, PerspectiveCamera, camera::look};
use glam::{Mat4, Vec3, Vec4};

/// three.js `LightShadow` karşılığı; varsayılanlar aynıdır.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// Haritanın (nokta ışığında her küp yüzünün) kenarı, piksel.
    pub map_size: u32,
    pub bias: f32,
    pub normal_bias: f32,
    /// Yumuşatma yarıçapı, harita pikseli.
    pub radius: f32,
    pub intensity: f32,
    pub near: f32,
    /// Nokta ışığında `distance > 0` ise onun yerine `distance` geçerlidir.
    pub far: f32,
    /// Yalnız yönlü ışık: gölge kamerasının yeri. Kamera `-direction` yönüne bakar.
    pub position: Vec3,
    /// Yalnız yönlü ışık: gölge alanının yarı genişliği ve yarı yüksekliği.
    pub half_extent: [f32; 2],
}

impl Default for Shadow {
    fn default() -> Self {
        Self {
            map_size: 512,
            bias: 0.0,
            normal_bias: 0.0,
            radius: 1.0,
            intensity: 1.0,
            near: 0.5,
            far: 500.0,
            position: Vec3::Y,
            half_extent: [5.0; 2],
        }
    }
}

impl Shadow {
    /// Yönlü ışık için `center` çevresindeki küreyi kaplayan ayar. `direction`: ışığa doğru.
    pub fn around(center: Vec3, radius: f32, direction: Vec3) -> Self {
        Self {
            position: center + direction.normalize_or(Vec3::Y) * (2.0 * radius),
            near: radius,
            far: 3.0 * radius,
            half_extent: [radius; 2],
            ..Self::default()
        }
    }
}

/// Gölge haritasının bir çizimi: yönlü ışıkta 1, nokta ışığında 6 tane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowView {
    pub view: Mat4,
    pub projection: Mat4,
    pub frustum: Frustum,
}

/// Küp yüzlerinin bakış ve yukarı yönleri: three.js r188 `PointShadowNode.js`, WebGPU düzeni.
/// Katman 0 (+X) -X'e bakarak çizilir; örneklerken yönün x bileşeni ters çevrilir.
const FACES: [(Vec3, Vec3); 6] = [
    (Vec3::NEG_X, Vec3::Y),
    (Vec3::X, Vec3::Y),
    (Vec3::Y, Vec3::NEG_Z),
    (Vec3::NEG_Y, Vec3::Z),
    (Vec3::Z, Vec3::Y),
    (Vec3::NEG_Z, Vec3::Y),
];

impl Light {
    pub fn shadow(&self) -> Option<&Shadow> {
        match self {
            Light::Ambient { .. } => None,
            Light::Directional { shadow, .. } | Light::Point { shadow, .. } => shadow.as_ref(),
        }
    }

    /// Gölge çizimlerini `out`'a ekler; gölgesiz ışıkta bir şey yapmaz.
    pub fn shadow_views(&self, out: &mut Vec<ShadowView>) {
        match *self {
            Light::Directional {
                direction,
                shadow: Some(s),
                ..
            } => {
                let view = look(s.position, direction, Vec3::Y);
                let [w, h] = s.half_extent;
                let depth = (s.near - s.far).recip();
                let projection = Mat4::from_rows(
                    Vec4::X / w,
                    Vec4::Y / h,
                    Vec4::new(0.0, 0.0, depth, depth * s.near),
                    Vec4::W,
                );
                let m = projection * view;
                let (x, y, z) = (m.row(0), m.row(1), m.row(2));
                let one = Vec4::W;
                out.push(ShadowView {
                    view,
                    projection,
                    frustum: Frustum(
                        [one - x, one + x, one + y, one - y, one - z, z]
                            .map(|p| p / p.truncate().length()),
                    ),
                });
            }
            Light::Point {
                position,
                distance,
                shadow: Some(s),
                ..
            } => {
                let far = if distance > 0.0 { distance } else { s.far };
                out.extend(FACES.map(|(direction, up)| {
                    let camera = PerspectiveCamera {
                        position,
                        target: position + direction,
                        up,
                        ..PerspectiveCamera::new(90.0, 1.0, s.near, far)
                    };
                    ShadowView {
                        // Uzak konumda `position + direction` yönü yuvarlar; yönü doğrudan ver.
                        view: look(position, -direction, up),
                        projection: camera.projection(),
                        frustum: camera.frustum(),
                    }
                }));
            }
            _ => {}
        }
    }
}
