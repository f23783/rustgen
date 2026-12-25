use ucgen_core::{MeshRef, NONE, Shading, Side};
use wgpu::util::DrawIndexedIndirectArgs as Draw;

pub const VARIANTS: usize = 4;

pub fn variant(shading: Shading, side: Side) -> usize {
    usize::from(shading == Shading::Standard) * 2 + usize::from(side == Side::Double)
}

#[derive(Default)]
pub struct Layout {
    pub node_batch: Vec<u32>,
    pub bases: Vec<u32>,
    pub variants: Vec<usize>,
    pub draws: Vec<Draw>,
    table: Vec<u32>,
}

impl Layout {
    pub fn rebuild(&mut self, meshes: &[MeshRef], variants: &[usize], geometry_draws: &[Draw]) {
        self.table.clear();
        self.table.resize(VARIANTS * geometry_draws.len(), NONE);
        self.node_batch.clear();
        self.bases.clear();
        self.variants.clear();
        self.draws.clear();

        for mesh in meshes {
            if mesh.geometry == NONE || mesh.visible == 0 {
                self.node_batch.push(NONE);
                continue;
            }
            let geometry = mesh.geometry as usize;
            let variant = variants[mesh.material as usize];
            let group = &mut self.table[geometry * VARIANTS + variant];
            if *group == NONE {
                *group = self.draws.len() as u32;
                self.draws.push(geometry_draws[geometry]);
                self.variants.push(variant);
                self.bases.push(0);
            }
            self.bases[*group as usize] += 1;
            self.node_batch.push(*group);
        }

        // A1: replace counts with exclusive bases. Each group can append at
        // most its count, so the ranges are disjoint and fit in meshes.len().
        let mut next = 0;
        for count in &mut self.bases {
            let size = *count;
            *count = next;
            next += size;
        }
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
            _pad: 0,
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
}
