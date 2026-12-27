use rustgen_core::{Alpha, CAST, Material, MeshRef, NONE, Shading, Side};
use wgpu::util::DrawIndexedIndirectArgs as Draw;

pub const MORPH: usize = 1 << (usize::BITS - 3);
pub const DEFORM: usize = MORPH | SKIN;
pub const SKIN: usize = 1 << (usize::BITS - 2);
pub const BLEND: usize = 1 << (usize::BITS - 1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Variant {
    pub morph: bool,
    pub skin: bool,
    pub standard: bool,
    pub double: bool,
    pub blend: bool,
    pub mask: bool,
    pub flat: bool,
    pub colors: bool,
    pub ext: bool,
    pub maps: [bool; 5],
}

impl Variant {
    pub fn new(m: &Material) -> Self {
        let maps = m.maps();
        Self {
            morph: false,
            skin: false,
            standard: m.shading == Shading::Standard,
            double: m.side == Side::Double,
            blend: m.alpha == Alpha::Blend,
            mask: matches!(m.alpha, Alpha::Mask(_)),
            flat: m.flat_shading,
            colors: m.vertex_colors,
            ext: m.vertex_colors
                || m.normal_map.is_some()
                || maps.iter().flatten().any(|map| map.uv_set == 1),
            maps: maps.map(|m| m.is_some()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Class {
    pub variant: Variant,
    pub set: Option<usize>,
}

#[derive(Default)]
pub struct Layout {
    pub instances: u32,
    pub caster_materials: Option<Vec<bool>>,
    pub node_batch: Vec<u32>,
    pub bases: Vec<u32>,
    pub variants: Vec<usize>,
    pub draws: Vec<Draw>,
    pub transparent: Vec<u32>,
    table: Vec<u32>,
    branches: Vec<[u32; 16]>,
}

impl Layout {
    pub fn shadows() -> Self {
        Self {
            caster_materials: Some(Vec::new()),
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub fn rebuild(&mut self, meshes: &[MeshRef], variants: &[usize], geometry_draws: &[Draw]) {
        self.group(meshes, variants, geometry_draws, true, &[]);
    }

    // Changing a map set or shading variant does not change transparent membership.
    pub fn group(
        &mut self,
        meshes: &[MeshRef],
        variants: &[usize],
        geometry_draws: &[Draw],
        collect_transparent: bool,
        geometries: &[std::sync::Arc<rustgen_core::Geometry>],
    ) {
        let width = variants
            .iter()
            .copied()
            .filter(|v| v & BLEND == 0)
            .max()
            .map_or(0, |v| v + 1);
        let offset = width;
        let width = if meshes.iter().any(|m| m.visible > 1) {
            2 * width
        } else {
            width
        };
        let cells = width.saturating_mul(geometry_draws.len());
        // Use a fixed-depth radix table for sparse class × geometry products.
        // One root per geometry, one nibble per level. Neither path hashes nodes.
        let sparse = cells > meshes.len().saturating_mul(4).max(4096);
        let levels = width.saturating_sub(1).checked_ilog2().unwrap_or(0) / 4 + 1;
        self.table.clear();
        self.table
            .resize(if sparse { geometry_draws.len() } else { cells }, NONE);
        self.branches.clear();
        self.node_batch.clear();
        self.bases.clear();
        self.variants.clear();
        self.draws.clear();
        if collect_transparent {
            self.transparent.clear();
        }

        if let Some(used) = &mut self.caster_materials {
            used.clear();
            used.resize(variants.len(), false);
        }
        for (slot, mesh) in meshes.iter().enumerate() {
            if mesh.geometry == NONE || mesh.visible == 0 {
                self.node_batch.push(NONE);
                continue;
            }
            if let Some(used) = &mut self.caster_materials {
                if mesh.flags & CAST == 0 {
                    self.node_batch.push(NONE);
                    continue;
                }
                used[mesh.material as usize] = true;
            }
            let geometry = mesh.geometry as usize;
            let variant = variants[mesh.material as usize];
            if variant & BLEND != 0 {
                if collect_transparent {
                    self.transparent.push(slot as u32);
                }
                self.node_batch.push(NONE);
                continue;
            }
            let skinned = mesh.visible > 1;
            let key = if skinned { variant | SKIN } else { variant };
            let variant = if skinned { variant + offset } else { variant };
            let group = if sparse {
                let mut cell = self.table[geometry];
                if cell == NONE {
                    cell = self.branches.len() as u32;
                    self.table[geometry] = cell;
                    self.branches.push([NONE; 16]);
                }
                for digit in (1..levels).rev() {
                    let key = (variant >> (digit * 4)) & 15;
                    if self.branches[cell as usize][key] == NONE {
                        self.branches[cell as usize][key] = self.branches.len() as u32;
                        self.branches.push([NONE; 16]);
                    }
                    cell = self.branches[cell as usize][key];
                }
                &mut self.branches[cell as usize][variant & 15]
            } else {
                &mut self.table[geometry * width + variant]
            };
            if *group == NONE {
                *group = self.draws.len() as u32;
                self.draws.push(geometry_draws[geometry]);
                let morph = geometries.get(geometry).is_some_and(|g| g.morph.is_some());
                self.variants.push(if morph { key | MORPH } else { key });
                self.bases.push(0);
            }
            self.bases[*group as usize] += 1;
            self.node_batch.push(*group);
        }

        let mut next = 0;
        for count in &mut self.bases {
            let size = *count;
            *count = next;
            next += size;
        }
        self.instances = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_keys_and_disjoint_intervals() {
        let mesh = |geometry, material, visible| MeshRef {
            geometry,
            material,
            visible,
            flags: 0,
        };
        let meshes = [
            mesh(1, 0, 1),
            mesh(0, 0, 1),
            mesh(1, 1, 1),
            mesh(1, 2, 1),
            mesh(NONE, NONE, 1),
            mesh(0, 1, 0),
            mesh(1, 0, 1),
        ];
        let mut layout = Layout::default();
        let draws = [
            Draw::default(),
            Draw {
                first_index: 12,
                ..Default::default()
            },
        ];
        layout.rebuild(&meshes, &[2, 2, 3], &draws);
        assert_eq!(layout.node_batch, [0, 1, 0, 2, NONE, NONE, 0]);
        assert_eq!(layout.bases, [0, 3, 4]);
        assert_eq!(layout.variants, [2, 2, 3]);
        assert_eq!(layout.draws[0].first_index, 12);
        layout.rebuild(&meshes, &[2, 2, 2], &draws);
        assert_eq!(layout.bases, [0, 4]);
        assert_eq!(layout.draws.len(), 2);
    }

    #[test]
    fn sparse_pairs_share_only_matching_class_and_geometry() {
        let mut layout = Layout::default();
        let mesh = |geometry, material| MeshRef {
            geometry,
            material,
            visible: 1,
            flags: 0,
        };
        let meshes = [
            mesh(10, 0),
            mesh(10, 1),
            mesh(11, 0),
            mesh(10, 2),
            mesh(10, 0),
            mesh(11, 3),
        ];
        let draws = vec![Draw::default(); 100];
        layout.rebuild(&meshes, &[1, 17, 257, BLEND], &draws);
        assert_eq!(layout.node_batch, [0, 1, 2, 3, 0, NONE]);
        assert_eq!(layout.bases, [0, 2, 3, 4]);
        assert_eq!(layout.transparent, [5]);
        layout.group(&meshes, &[1, 1, 257, BLEND], &draws, false, &[]);
        assert_eq!(layout.node_batch, [0, 0, 1, 2, 0, NONE]);
        assert_eq!(layout.transparent, [5]);
    }
}
