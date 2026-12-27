use crate::{Error, invalid};
use gltf::{
    Accessor, Primitive, Semantic,
    accessor::{DataType, Dimensions},
    mesh::Mode,
};
use rustgen_core::{Geometry, MorphTarget, Vertex, VertexExt, VertexSkin};

pub(super) fn views<'a>(
    model: &gltf::Document,
    buffers: &'a [Vec<u8>],
) -> Result<Vec<&'a [u8]>, Error> {
    model
        .views()
        .map(|v| {
            buffers[v.buffer().index()]
                .get(v.offset()..)
                .and_then(|b| b.get(..v.length()))
                .ok_or_else(|| invalid("bufferView outside the buffer"))
        })
        .collect()
}

// count * stride yerine son elemanın bittiği baytı denetle. Son satırın
// sonunda dolgu olması gerekmez.
fn rows(
    bytes: &[u8],
    offset: usize,
    count: usize,
    stride: usize,
    size: usize,
) -> Result<std::slice::Chunks<'_, u8>, Error> {
    let end = count
        .checked_sub(1)
        .and_then(|n| n.checked_mul(stride))
        .and_then(|n| n.checked_add(size))
        .filter(|_| stride >= size);
    let data = end
        .and_then(|len| bytes.get(offset..)?.get(..len))
        .ok_or_else(|| invalid("accessor outside the bufferView"))?;
    Ok(data.chunks(stride))
}

fn unsigned(bytes: &[u8]) -> u32 {
    let mut word = [0; 4];
    word[..bytes.len()].copy_from_slice(bytes);
    u32::from_le_bytes(word)
}

// Bir erişimci için geçici, genişletilmiş tampon ayırmadan önce tabanı,
// ardından seyrek değişiklikleri aynı hedefe yaz.
fn visit(
    a: &Accessor<'_>,
    views: &[&[u8]],
    mut write: impl FnMut(usize, &[u8]) -> Result<(), Error>,
    check_only: bool,
) -> Result<(), Error> {
    let size = a.size();
    if a.count() == 0 || a.count() > u32::MAX as usize {
        return Err(invalid("accessor count"));
    }
    if let Some(v) = a.view() {
        let base = rows(
            views[v.index()],
            a.offset(),
            a.count(),
            v.stride().unwrap_or(size),
            size,
        )?;
        if !check_only {
            for (i, row) in base.enumerate() {
                write(i, &row[..size])?;
            }
        }
    } else if a.offset() != 0 || a.count() > 1 << 20 {
        return Err(invalid("size or offset of an accessor without a base"));
    }
    if let Some(s) = a.sparse() {
        if s.count() > a.count() {
            return Err(invalid("sparse count"));
        }
        let idx = s.indices();
        let val = s.values();
        let width = idx.index_type().size();
        let keys = rows(
            views[idx.view().index()],
            idx.offset(),
            s.count(),
            width,
            width,
        )?;
        let values = rows(
            views[val.view().index()],
            val.offset(),
            s.count(),
            size,
            size,
        )?;
        let mut last = None;
        for (key, row) in keys.zip(values) {
            let i = unsigned(key) as usize;
            if i >= a.count() || last.is_some_and(|prev| i <= prev) {
                return Err(invalid("sparse index"));
            }
            last = Some(i);
            if !check_only {
                write(i, row)?;
            }
        }
    }
    Ok(())
}

/// Sonlu sayılar, `dims` bileşenli satırlar halinde.
pub(super) fn floats(
    a: &Accessor<'_>,
    views: &[&[u8]],
    dims: Dimensions,
) -> Result<Vec<f32>, Error> {
    if a.dimensions() != dims || a.data_type() == DataType::U32 {
        return Err(invalid("accessor type"));
    }
    let (ty, n) = (a.data_type(), dims.multiplicity());
    // Matris sütunları 4 bayta hizalıdır; yalnız f32 matris (ters bağlama) desteklenir.
    if dims == Dimensions::Mat4 && ty != DataType::F32 {
        return Err(invalid("matrix type"));
    }
    let mut out = vec![0.0; a.count() * n];
    let write = |i: usize, row: &[u8]| {
        for (x, bytes) in out[i * n..][..n]
            .iter_mut()
            .zip(row.chunks_exact(ty.size()))
        {
            *x = component(bytes, ty, a.normalized());
            if !x.is_finite() {
                return Err(invalid("non-finite number"));
            }
        }
        Ok(())
    };
    visit(a, views, write, false)?;
    Ok(out)
}

pub(super) fn validate(a: &Accessor<'_>, views: &[&[u8]]) -> Result<(), Error> {
    visit(a, views, |_, _| Ok(()), true)
}

fn component(bytes: &[u8], ty: DataType, normalized: bool) -> f32 {
    use DataType::*;
    let n = unsigned(bytes);
    let (x, scale) = match ty {
        I8 => (n as i8 as f32, 127.),
        U8 => (n as f32, 255.),
        I16 => (n as i16 as f32, 32767.),
        U16 => (n as f32, 65535.),
        U32 => (n as f32, u32::MAX as f32),
        F32 => return f32::from_bits(n),
    };
    if normalized { (x / scale).max(-1.) } else { x }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct Attributes {
    pub tangent: bool,
    pub color: bool,
    pub flat: bool,
}

impl Attributes {
    pub fn of(p: &Primitive<'_>) -> Self {
        Self {
            tangent: p.get(&Semantic::Tangents).is_some(),
            color: p.get(&Semantic::Colors(0)).is_some(),
            flat: p.get(&Semantic::Normals).is_none(),
        }
    }
}

pub(super) fn build(
    p: &Primitive<'_>,
    views: &[&[u8]],
    budget: &mut usize,
) -> Result<Geometry, Error> {
    use Dimensions::*;
    use Semantic::*;
    let count = p
        .get(&Positions)
        .ok_or_else(|| invalid("POSITION is missing"))?
        .count();
    let features = Attributes::of(p);
    let extended = features.color || features.tangent || p.get(&TexCoords(1)).is_some();
    let skinned = p.get(&Joints(0)).is_some() && p.get(&Weights(0)).is_some();
    let n = p.indices().map_or(count, |a| a.count());
    if n < 3 || (p.mode() == Mode::Triangles && !n.is_multiple_of(3)) {
        return Err(invalid("triangle index count"));
    }
    let vertex_bytes = size_of::<Vertex>()
        + if extended { size_of::<VertexExt>() } else { 0 }
        + if skinned { size_of::<VertexSkin>() } else { 0 };
    let index_bytes = if p.mode() == Mode::Triangles { 4 } else { 16 };
    *budget = count
        .checked_mul(vertex_bytes)
        .and_then(|b| budget.checked_sub(b))
        .and_then(|left| left.checked_sub(n.checked_mul(index_bytes)?))
        .and_then(|left| {
            let each = count.checked_mul(size_of::<[[f32; 3]; 2]>())?;
            left.checked_sub(each.checked_mul(p.morph_targets().len())?)
        })
        .ok_or_else(|| invalid("geometry memory limit"))?;
    let mut vertices = vec![
        Vertex {
            position: [0.; 3],
            normal: [0.; 3],
            uv: [0.; 2]
        };
        count
    ];
    let mut ext = vec![VertexExt::default(); if extended { count } else { 0 }];
    let empty = VertexSkin {
        joints: [0; 4],
        weights: [0.; 4],
    };
    let mut skin = vec![empty; if skinned { count } else { 0 }];
    for (semantic, a) in p.attributes() {
        let dims = match semantic {
            Positions | Normals => Vec3,
            TexCoords(0 | 1) => Vec2,
            Tangents => Vec4,
            Colors(0) if a.dimensions() == Vec3 => Vec3,
            Colors(0) => Vec4,
            Joints(0) | Weights(0) if skinned => Vec4,
            _ => continue,
        };
        if a.count() != count || a.dimensions() != dims {
            return Err(invalid("vertex attribute size"));
        }
        if semantic == Colors(0) && a.view().is_none() {
            for v in &mut ext {
                v.color[..dims.multiplicity()].fill(0.);
            }
        }
        let ty = a.data_type();
        if semantic == Joints(0) && !matches!(ty, DataType::U8 | DataType::U16) {
            return Err(invalid("JOINTS_0 type"));
        }
        visit(
            &a,
            views,
            |i, row| {
                if semantic == Joints(0) {
                    for (x, bytes) in skin[i].joints.iter_mut().zip(row.chunks_exact(ty.size())) {
                        *x = unsigned(bytes) as u16;
                    }
                    return Ok(());
                }
                let dest: &mut [f32] = match semantic {
                    Positions => &mut vertices[i].position,
                    Normals => &mut vertices[i].normal,
                    TexCoords(0) => &mut vertices[i].uv,
                    TexCoords(1) => &mut ext[i].uv1,
                    Tangents => &mut ext[i].tangent,
                    Colors(0) => &mut ext[i].color,
                    Weights(0) => &mut skin[i].weights,
                    _ => unreachable!(),
                };
                for (x, bytes) in dest.iter_mut().zip(row.chunks_exact(ty.size())) {
                    *x = component(bytes, ty, a.normalized());
                    if !x.is_finite() {
                        return Err(invalid("non-finite vertex"));
                    }
                }
                Ok(())
            },
            false,
        )?;
    }
    let mut indices = if let Some(a) = p.indices() {
        if a.dimensions() != Scalar
            || a.normalized()
            || !matches!(a.data_type(), DataType::U8 | DataType::U16 | DataType::U32)
        {
            return Err(invalid("index type"));
        }
        let mut data = vec![0; n];
        visit(
            &a,
            views,
            |i, bytes| {
                data[i] = unsigned(bytes);
                Ok(())
            },
            false,
        )?;
        if data.iter().any(|&i| i as usize >= count) {
            return Err(invalid("index beyond the vertices"));
        }
        data
    } else {
        (0..count as u32).collect()
    };
    if p.mode() != Mode::Triangles {
        let mut triangles = Vec::with_capacity((n - 2) * 3);
        for (i, tri) in indices.windows(3).enumerate() {
            if p.mode() == Mode::TriangleFan {
                triangles.extend([indices[0], tri[1], tri[2]]);
            } else if i % 2 == 0 {
                triangles.extend_from_slice(tri);
            } else {
                triangles.extend([tri[2], tri[1], tri[0]]);
            }
        }
        indices = triangles;
    }
    let mut geometry = Geometry::new(vertices, indices);
    geometry.ext = ext;
    // three.js `SkinnedMesh.normalizeSkinWeights`
    for v in &mut skin {
        let sum: f32 = v.weights.iter().map(|w| w.abs()).sum();
        v.weights = if sum > 0.0 {
            v.weights.map(|w| w / sum)
        } else {
            [1.0, 0.0, 0.0, 0.0]
        };
    }
    geometry.skin = skin;
    geometry.set_morph(&morph_targets(p, views, count)?);
    Ok(geometry)
}

/// three.js gibi: teğet hedefi yok sayılır, normali olmayan geometride normal hedefi de.
fn morph_targets(
    p: &Primitive<'_>,
    views: &[&[u8]],
    count: usize,
) -> Result<Vec<MorphTarget>, Error> {
    let read = |a: Option<Accessor<'_>>| {
        let Some(a) = a else { return Ok(Vec::new()) };
        if a.count() != count {
            return Err(invalid("morph target size"));
        }
        let values = floats(&a, views, Dimensions::Vec3)?;
        Ok(values.as_chunks::<3>().0.to_vec())
    };
    let smooth = p.get(&Semantic::Normals).is_some();
    p.morph_targets()
        .map(|t| {
            Ok(MorphTarget {
                position: read(t.positions())?,
                normal: read(t.normals().filter(|_| smooth))?,
                color: Vec::new(),
            })
        })
        .collect()
}
