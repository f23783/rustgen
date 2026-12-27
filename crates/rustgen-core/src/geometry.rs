use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// Az kullanılan köşe verisi ayrı tampondadır; düz geometriler bunun bedelini ödemez.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct VertexExt {
    /// xyz teğet, w yön (±1). Sıfır: teğet yok, shader türevden hesaplar.
    pub tangent: [f32; 4],
    /// Doğrusal uzayda köşe rengi
    pub color: [f32; 4],
    pub uv1: [f32; 2],
}
impl Default for VertexExt {
    fn default() -> Self {
        Self {
            tangent: [0.; 4],
            color: [1.; 4],
            uv1: [0.; 2],
        }
    }
}

#[derive(Clone, Debug)]
pub struct Geometry {
    pub vertices: Vec<Vertex>,
    /// Boş ya da `vertices` ile aynı uzunlukta
    pub ext: Vec<VertexExt>,
    /// Boş ya da `vertices` ile aynı uzunlukta
    pub skin: Vec<crate::VertexSkin>,
    /// `set_morph` kurar
    pub morph: Option<crate::Morph>,
    pub indices: Vec<u32>,
    /// yerel uzayda, morph uygulanmamış köşeleri kapsayan küre: xyz merkez, w yarıçap
    pub sphere: [f32; 4],
}

// three.js ara hesapları Number ile yapar ve köşe tamponunda f32'ye geçer.
fn vertex(position: DVec3, normal: DVec3, u: f64, v: f64) -> Vertex {
    Vertex {
        position: position.as_vec3().to_array(),
        normal: normal.as_vec3().to_array(),
        uv: [u as f32, v as f32],
    }
}

fn quad(indices: &mut Vec<u32>, a: u32, b: u32) {
    indices.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
}

/// Üreteçler three.js r188 ile aynı köşe/indeks sayısını, sırasını ve sarım yönünü verir.
impl Geometry {
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Self {
        let positions = vertices
            .iter()
            .map(|v| DVec3::from_array(v.position.map(f64::from)));
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for p in positions.clone() {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let center = if vertices.is_empty() {
            DVec3::ZERO
        } else {
            (lo + hi) * 0.5
        };
        let radius = positions
            .map(|p| p.distance_squared(center))
            .fold(0.0, f64::max)
            .sqrt();
        Self {
            vertices,
            ext: Vec::new(),
            skin: Vec::new(),
            morph: None,
            indices,
            sphere: center.as_vec3().extend(radius as f32).to_array(),
        }
    }

    pub fn cuboid(w: f32, h: f32, d: f32) -> Self {
        let mut vertices = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);
        let size = [w, h, d].map(|s| f64::from(s) * 0.5);
        // +X, -X, +Y, -Y, +Z, -Z yüzlerinin yatay, dikey ve sabit eksenleri.
        for (u, v, k, du, dv, sign) in [
            (2, 1, 0, -1., -1., 1.),
            (2, 1, 0, 1., -1., -1.),
            (0, 2, 1, 1., 1., 1.),
            (0, 2, 1, 1., -1., -1.),
            (0, 1, 2, 1., -1., 1.),
            (0, 1, 2, -1., -1., -1.),
        ] {
            let base = vertices.len() as u32;
            let mut p = DVec3::ZERO;
            p[k] = size[k] * sign;
            let mut n = DVec3::ZERO;
            n[k] = if p[k] > 0.0 { 1.0 } else { -1.0 };
            for y in [0., 1.] {
                p[v] = (2. * y - 1.) * size[v] * dv;
                for x in [0., 1.] {
                    p[u] = (2. * x - 1.) * size[u] * du;
                    vertices.push(vertex(p, n, x, 1. - y));
                }
            }
            quad(&mut indices, base, base + 2);
        }
        Self::new(vertices, indices)
    }

    pub fn plane(w: f32, h: f32, w_seg: u32, h_seg: u32) -> Self {
        let (w, h) = (w as f64, h as f64);
        let mut vertices = Vec::with_capacity(((w_seg + 1) * (h_seg + 1)) as usize);
        let mut indices = Vec::with_capacity((6 * w_seg * h_seg) as usize);
        for y in 0..=h_seg {
            let py = y as f64 * (h / h_seg as f64) - h * 0.5;
            for x in 0..=w_seg {
                let px = x as f64 * (w / w_seg as f64) - w * 0.5;
                let a = vertices.len() as u32;
                vertices.push(vertex(
                    DVec3::new(px, -py, 0.),
                    DVec3::Z,
                    x as f64 / w_seg as f64,
                    1. - y as f64 / h_seg as f64,
                ));
                if x < w_seg && y < h_seg {
                    quad(&mut indices, a, a + w_seg + 1);
                }
            }
        }
        Self::new(vertices, indices)
    }

    pub fn sphere(radius: f32, w_seg: u32, h_seg: u32) -> Self {
        let (r, w, h) = (radius as f64, w_seg.max(3), h_seg.max(2));
        let mut vertices = Vec::with_capacity(((w + 1) * (h + 1)) as usize);
        let mut indices = Vec::with_capacity((6 * w * (h - 1)) as usize);
        for iy in 0..=h {
            let v = iy as f64 / h as f64;
            let y = r * (v * PI).cos();
            let ring = (r * r - y * y).sqrt();
            let offset = if iy == 0 {
                0.5
            } else if iy == h {
                -0.5
            } else {
                0.
            } / w as f64;
            for ix in 0..=w {
                let u = ix as f64 / w as f64;
                let (sin, cos) = (u * TAU).sin_cos();
                let p = DVec3::new(-ring * cos, y, ring * sin);
                let b = vertices.len() as u32;
                vertices.push(vertex(p, p.normalize_or_zero(), u + offset, 1. - v));
                if ix < w && iy < h {
                    let c = b + w + 1;
                    if iy > 0 {
                        indices.extend_from_slice(&[b + 1, b, c + 1]);
                    }
                    if iy + 1 < h {
                        indices.extend_from_slice(&[b, c, c + 1]);
                    }
                }
            }
        }
        Self::new(vertices, indices)
    }

    pub fn cylinder(
        r_top: f32,
        r_bottom: f32,
        h: f32,
        radial: u32,
        h_seg: u32,
        open: bool,
    ) -> Self {
        let (top, bottom, h) = (r_top as f64, r_bottom as f64, h as f64);
        let slope = (bottom - top) / h;
        let caps = if open {
            0
        } else {
            u32::from(top > 0.) + u32::from(bottom > 0.)
        };
        let mut vertices =
            Vec::with_capacity(((radial + 1) * (h_seg + 1) + caps * (2 * radial + 1)) as usize);
        let mut indices = Vec::with_capacity((3 * radial * (2 * h_seg + caps)) as usize);
        for y in 0..=h_seg {
            let v = y as f64 / h_seg as f64;
            let r = v * (bottom - top) + top;
            for x in 0..=radial {
                let u = x as f64 / radial as f64;
                let (sin, cos) = (u * TAU).sin_cos();
                vertices.push(vertex(
                    DVec3::new(r * sin, -v * h + h * 0.5, r * cos),
                    DVec3::new(sin, slope, cos).normalize(),
                    u,
                    1. - v,
                ));
            }
        }
        for x in 0..radial {
            for y in 0..h_seg {
                let a = y * (radial + 1) + x;
                let b = a + radial + 1;
                if top > 0. || y != 0 {
                    indices.extend_from_slice(&[a, b, a + 1]);
                }
                if bottom > 0. || y + 1 != h_seg {
                    indices.extend_from_slice(&[b, b + 1, a + 1]);
                }
            }
        }
        if !open {
            for (r, sign) in [(top, 1.), (bottom, -1.)] {
                if r <= 0. {
                    continue;
                }
                let center = vertices.len() as u32;
                let y = h * 0.5 * sign;
                let n = DVec3::new(0., sign, 0.);
                let middle = vertex(DVec3::new(0., y, 0.), n, 0.5, 0.5);
                vertices.resize(vertices.len() + radial as usize, middle);
                for x in 0..=radial {
                    let (sin, cos) = (x as f64 / radial as f64 * TAU).sin_cos();
                    vertices.push(vertex(
                        DVec3::new(r * sin, y, r * cos),
                        n,
                        cos * 0.5 + 0.5,
                        sin * 0.5 * sign + 0.5,
                    ));
                    if x < radial {
                        let c = center + x;
                        let i = c + radial;
                        if sign > 0. {
                            indices.extend_from_slice(&[i, i + 1, c]);
                        } else {
                            indices.extend_from_slice(&[i + 1, i, c]);
                        }
                    }
                }
            }
        }
        Self::new(vertices, indices)
    }

    pub fn cone(radius: f32, h: f32, radial: u32) -> Self {
        Self::cylinder(0., radius, h, radial, 1, false)
    }

    pub fn torus(radius: f32, tube: f32, radial: u32, tubular: u32) -> Self {
        let (r, t) = (radius as f64, tube as f64);
        let mut vertices = Vec::with_capacity(((radial + 1) * (tubular + 1)) as usize);
        let mut indices = Vec::with_capacity((6 * radial * tubular) as usize);
        for j in 0..=radial {
            let v = j as f64 / radial as f64;
            let (sv, cv) = (v * TAU).sin_cos();
            for i in 0..=tubular {
                let u = i as f64 / tubular as f64;
                let (su, cu) = (u * TAU).sin_cos();
                let p = DVec3::new((r + t * cv) * cu, (r + t * cv) * su, t * sv);
                let center = DVec3::new(r * cu, r * su, 0.);
                let b = vertices.len() as u32;
                vertices.push(vertex(p, (p - center).normalize_or_zero(), u, v));
                if i < tubular && j < radial {
                    quad(&mut indices, b + tubular + 1, b);
                }
            }
        }
        Self::new(vertices, indices)
    }
}
