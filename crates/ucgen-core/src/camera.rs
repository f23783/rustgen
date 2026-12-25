use glam::{Mat4, Vec3, Vec4};

/// three.js `PerspectiveCamera` karşılığı. `fov_y` derece. Derinlik aralığı WebGPU'nunki: 0 (yakın) .. 1 (uzak).
#[derive(Clone, Debug)]
pub struct PerspectiveCamera {
    pub fov_y: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
}

/// Altı düzlem, `xyz` birim normal (içe bakar), `w` uzaklık: `dot(n, p) + w >= 0` içeridedir.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum(pub [Vec4; 6]);

impl PerspectiveCamera {
    pub fn new(fov_y: f32, aspect: f32, near: f32, far: f32) -> Self {
        Self {
            fov_y,
            aspect,
            near,
            far,
            position: Vec3::ZERO,
            target: Vec3::NEG_Z,
            up: Vec3::Y,
        }
    }
    pub fn view(&self) -> Mat4 {
        look(self.position, self.position - self.target, self.up)
    }
    pub fn projection(&self) -> Mat4 {
        let y = (0.5 * self.fov_y.to_radians()).tan().recip();
        let c = self.far / (self.near - self.far);
        Mat4::from_rows(
            Vec4::X * (y / self.aspect),
            Vec4::Y * y,
            Vec4::new(0.0, 0.0, c, c * self.near),
            -Vec4::Z,
        )
    }
    pub fn view_projection(&self) -> Mat4 {
        self.projection() * self.view()
    }
    pub fn frustum(&self) -> Frustum {
        perspective_frustum(self.view_projection(), self.near, self.far)
    }
}

/// three.js `Matrix4.lookAt` + tersi. `back`: kameranın arkasına doğru.
pub(crate) fn look(eye: Vec3, back: Vec3, up: Vec3) -> Mat4 {
    let mut z = back.try_normalize().unwrap_or(Vec3::Z);
    let up = up.try_normalize().unwrap_or(Vec3::Y);
    // three.js lookAt: bakış ve yukarı yönleri paralelse ekseni hafifçe kaydır.
    if up.cross(z).length_squared() == 0.0 {
        if up.z.abs() == 1.0 {
            z.x += 0.0001;
        } else {
            z.z += 0.0001;
        }
        z = z.normalize();
    }
    let x = up.cross(z).normalize();
    let y = z.cross(x);
    let row = |axis: Vec3| axis.extend(-axis.dot(eye));
    Mat4::from_rows(row(x), row(y), row(z), Vec4::W)
}

fn perspective_frustum(m: Mat4, near: f32, far: f32) -> Frustum {
    let (x, y, w) = (m.row(0), m.row(1), m.row(3));
    // w bakış doğrultusundaki uzaklıktır. Uzak düzlem için w-z farkında
    // birbirine çok yakın f32 katsayıların çıkarılmasını önle.
    let far = Vec4::W * far - w;
    let near = w - Vec4::W * near;
    Frustum([w - x, w + x, w + y, w - y, far, near].map(|p| p / p.truncate().length()))
}

impl Frustum {
    pub fn intersects_sphere(&self, center: Vec3, radius: f32) -> bool {
        self.0.iter().all(|p| p.dot(center.extend(1.0)) >= -radius)
    }
}
