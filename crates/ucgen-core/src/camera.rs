use glam::{Mat4, Vec3, Vec4};

/// three.js `PerspectiveCamera` karşılığı. `fov_y` derece. Derinlik aralığı WebGPU'nunki: 0 (yakın) .. 1 (uzak).
#[derive(Clone, Debug)]
pub struct PerspectiveCamera { pub fov_y: f32, pub aspect: f32, pub near: f32, pub far: f32, pub position: Vec3, pub target: Vec3, pub up: Vec3 }

/// Altı düzlem, `xyz` birim normal (içe bakar), `w` uzaklık: `dot(n, p) + w >= 0` içeridedir.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum(pub [Vec4; 6]);

impl PerspectiveCamera {
    pub fn new(fov_y: f32, aspect: f32, near: f32, far: f32) -> Self { todo!() }
    pub fn view(&self) -> Mat4 { todo!() }
    pub fn projection(&self) -> Mat4 { todo!() }
    pub fn view_projection(&self) -> Mat4 { todo!() }
    pub fn frustum(&self) -> Frustum { todo!() }
}
impl Frustum { pub fn intersects_sphere(&self, center: Vec3, radius: f32) -> bool { todo!() } }
