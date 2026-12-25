use bytemuck::{Pod, Zeroable};
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct Vertex { pub position: [f32; 3], pub normal: [f32; 3], pub uv: [f32; 2] }

#[derive(Clone, Debug)]
pub struct Geometry { pub vertices: Vec<Vertex>, pub indices: Vec<u32>, /// yerel uzayda kapsayan küre: xyz merkez, w yarıçap
    pub sphere: [f32; 4] }

/// Üreteçler three.js r188 ile aynı köşe/indeks sayısını, sırasını ve sarım yönünü verir.
impl Geometry {
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Self { todo!() }
    pub fn cuboid(w: f32, h: f32, d: f32) -> Self { todo!() }
    pub fn plane(w: f32, h: f32, w_seg: u32, h_seg: u32) -> Self { todo!() }
    pub fn sphere(radius: f32, w_seg: u32, h_seg: u32) -> Self { todo!() }
    pub fn cylinder(r_top: f32, r_bottom: f32, h: f32, radial: u32, h_seg: u32, open: bool) -> Self { todo!() }
    pub fn cone(radius: f32, h: f32, radial: u32) -> Self { todo!() }
    pub fn torus(radius: f32, tube: f32, radial: u32, tubular: u32) -> Self { todo!() }
}
