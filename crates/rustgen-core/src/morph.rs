//! Morph hedefleri: köşelerin ağırlıkla karışan kaymaları. Algoritma ve bedeli `.lean-algo/lean/LeanAlgo/Morph.lean`.
use crate::{Geometry, NodeId, Vertex, VertexExt};
use glam::{Vec3, Vec4};

/// Bir hedefin temel hale göre kaymaları. Boş dizi: hedef o niteliği oynatmaz.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MorphTarget {
    pub position: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
    pub color: Vec<[f32; 4]>,
}

/// Hedeflerin GPU'ya giden sıkışık hali: köşe başına bit haritası ve yalnız sıfırdan farklı kaymalar.
#[derive(Clone, Debug, PartialEq)]
pub struct Morph {
    targets: usize,
    stride: usize,
    rows: Vec<[u32; 2]>,
    deltas: Vec<f32>,
    /// Hedef başına en büyük kayma
    reach: Vec<f64>,
    /// Köşelerin yerel sıfıra en büyük uzaklığı
    extent: f64,
}

impl Morph {
    fn new(vertices: &[Vertex], targets: &[MorphTarget]) -> Self {
        let length = |p: Vec3| p.as_dvec3().length();
        let extent = vertices.iter().map(|v| length(v.position.into()));
        let extent = extent.fold(0.0, f64::max);
        let vertices = vertices.len();
        let any = |f: fn(&MorphTarget) -> bool| targets.iter().any(f);
        let stride = if any(|t| !t.color.is_empty()) {
            10
        } else if any(|t| !t.normal.is_empty()) {
            6
        } else {
            3
        };
        let words = targets.len().div_ceil(32);
        let delta = |t: &MorphTarget, v: usize| {
            let mut d = [0.0; 10];
            if let Some(p) = t.position.get(v) {
                d[..3].copy_from_slice(p);
            }
            if let Some(n) = t.normal.get(v) {
                d[3..6].copy_from_slice(n);
            }
            if let Some(c) = t.color.get(v) {
                d[6..].copy_from_slice(c);
            }
            d
        };
        let moves = |d: &[f32; 10]| d.iter().any(|&x| x != 0.0);
        let mut rows = vec![[0u32; 2]; vertices * words];
        let mut reach = Vec::with_capacity(targets.len());
        for (i, t) in targets.iter().enumerate() {
            for size in [t.position.len(), t.normal.len(), t.color.len()] {
                assert!(size == 0 || size == vertices, "morph hedefinin uzunluğu");
            }
            let mut far = 0.0f64;
            for v in 0..vertices {
                let d = delta(t, v);
                if moves(&d) {
                    rows[v * words + i / 32][0] |= 1 << (i % 32);
                    far = far.max(length(Vec3::from_slice(&d)));
                }
            }
            reach.push(far);
        }
        let mut count = 0usize;
        for row in &mut rows {
            row[1] = count as u32;
            count += row[0].count_ones() as usize;
        }
        assert!(
            count * stride <= u32::MAX as usize,
            "morph verisi çok büyük"
        );
        let mut deltas = vec![0.0; count * stride];
        for (i, t) in targets.iter().enumerate() {
            let below = (1u32 << (i % 32)) - 1;
            for v in 0..vertices {
                let [mask, first] = rows[v * words + i / 32];
                if mask >> (i % 32) & 1 != 0 {
                    let at = (first + (mask & below).count_ones()) as usize * stride;
                    deltas[at..at + stride].copy_from_slice(&delta(t, v)[..stride]);
                }
            }
        }
        Self {
            targets: targets.len(),
            stride,
            rows,
            deltas,
            reach,
            extent,
        }
    }

    pub fn targets(&self) -> usize {
        self.targets
    }
    /// Köşe başına harita sözcüğü sayısı.
    pub fn words(&self) -> usize {
        self.targets.div_ceil(32)
    }
    /// Bir kaymanın sayı adedi: 3 konum, 6 normal de var, 10 renk de var.
    pub fn stride(&self) -> usize {
        self.stride
    }
    /// `[köşe * words + sözcük]` = {hedef haritası, ilk kaymanın sırası}. Kaymalar hedef sırasıyla dizilir.
    pub fn rows(&self) -> &[[u32; 2]] {
        &self.rows
    }
    pub fn deltas(&self) -> &[f32] {
        &self.deltas
    }
    /// Köşelerin bu ağırlıklarla en çok ne kadar uzaklaşabileceği; shader'ın f32 toplamının yuvarlama payıyla.
    pub fn reach(&self, weights: &[f32]) -> f32 {
        let moves = self.reach.iter().zip(weights);
        let moves = moves
            .map(|(m, w)| m * f64::from(w.abs()))
            .filter(|&d| d > 0.0);
        let (count, sum) = moves.fold((0.0, 0.0), |(n, sum), d| (n + 1.0, sum + d));
        if count == 0.0 {
            return 0.0;
        }
        // Her hedef bir çarpma ve bir toplama yuvarlar, üç eksende.
        let slack = 2.0 * (count + 1.0) * f64::from(f32::EPSILON) * (self.extent + sum);
        ((sum + slack) as f32).next_up()
    }
    /// Hedefi köşe başına kaymalara açar.
    pub fn target(&self, i: usize) -> MorphTarget {
        let words = self.words();
        let n = self.rows.len() / words;
        let sized = |on: bool| if on { n } else { 0 };
        let mut out = MorphTarget {
            position: vec![[0.0; 3]; n],
            normal: vec![[0.0; 3]; sized(self.stride >= 6)],
            color: vec![[0.0; 4]; sized(self.stride == 10)],
        };
        for (v, row) in self.rows.chunks_exact(words).enumerate() {
            let [mask, first] = row[i / 32];
            if mask >> (i % 32) & 1 == 0 {
                continue;
            }
            let rank = (mask & ((1u32 << (i % 32)) - 1)).count_ones();
            let d = &self.deltas[(first + rank) as usize * self.stride..][..self.stride];
            out.position[v].copy_from_slice(&d[..3]);
            if let Some(n) = out.normal.get_mut(v) {
                n.copy_from_slice(&d[3..6]);
            }
            if let Some(c) = out.color.get_mut(v) {
                c.copy_from_slice(&d[6..]);
            }
        }
        out
    }
}

impl Geometry {
    /// Boş liste hedefleri kaldırır. Renk oynatan hedef, köşe rengi yoksa beyazdan başlar.
    pub fn set_morph(&mut self, targets: &[MorphTarget]) {
        if self.ext.is_empty() && targets.iter().any(|t| !t.color.is_empty()) {
            self.ext = vec![VertexExt::default(); self.vertices.len()];
        }
        let some = !targets.is_empty() && !self.vertices.is_empty();
        self.morph = some.then(|| Morph::new(&self.vertices, targets));
    }
}

/// Mesh'lerin ağırlıkları. Ağırlığı hiç yazılmamış düğüm burada yer tutmaz.
#[derive(Default)]
pub(crate) struct Weights {
    /// `NodeId::index` → sıra + 1
    at: Vec<u32>,
    list: Vec<Entry>,
    changed: Vec<NodeId>,
    version: u64,
}
struct Entry {
    node: NodeId,
    dirty: bool,
    values: Vec<f32>,
}

impl Weights {
    pub fn get(&self, id: NodeId) -> &[f32] {
        let at = self.at.get(id.index as usize).copied().unwrap_or(0);
        let entry = at.checked_sub(1).map(|i| &self.list[i as usize]);
        entry.map_or(&[], |e| &e.values)
    }
    pub fn set(&mut self, id: NodeId, first: usize, values: &[f32]) {
        let index = id.index as usize;
        if self.at.len() <= index {
            self.at.resize(index + 1, 0);
        }
        if self.at[index] == 0 {
            self.list.push(Entry {
                node: id,
                dirty: false,
                values: Vec::new(),
            });
            self.at[index] = self.list.len() as u32;
        }
        let e = &mut self.list[self.at[index] as usize - 1];
        if e.values.len() < first + values.len() {
            e.values.resize(first + values.len(), 0.0);
        }
        for (old, &new) in e.values[first..].iter_mut().zip(values) {
            // Sonlu olmayan ağırlık bütün köşeleri yok eder.
            let new = if new.is_finite() { new } else { 0.0 };
            if *old != new {
                *old = new;
                e.dirty = true;
            }
        }
    }
    pub fn remove(&mut self, index: u32) {
        let Some(at) = self.at.get_mut(index as usize) else {
            return;
        };
        let Some(i) = std::mem::take(at).checked_sub(1) else {
            return;
        };
        self.list.swap_remove(i as usize);
        if let Some(moved) = self.list.get(i as usize) {
            self.at[moved.node.index as usize] = i + 1;
        }
    }
    pub fn update(&mut self) {
        if !self.list.iter().any(|e| e.dirty) {
            return;
        }
        self.version += 1;
        self.changed.clear();
        for e in self.list.iter_mut().filter(|e| e.dirty) {
            e.dirty = false;
            self.changed.push(e.node);
        }
    }
    pub fn changed(&self) -> &[NodeId] {
        &self.changed
    }
    pub fn version(&self) -> u64 {
        self.version
    }
}

impl Morph {
    /// GPU'nun hesabı; testlerin hakemi.
    pub fn displace(&self, vertex: usize, weights: &[f32]) -> (Vec3, Vec3, Vec4) {
        let mut d = [0.0; 10];
        for (w, row) in self.rows[vertex * self.words()..][..self.words()]
            .iter()
            .enumerate()
        {
            let active = (0..32).filter(|b| weights.get(w * 32 + b).is_some_and(|&x| x != 0.0));
            let active = active.fold(0, |m, b| m | 1u32 << b);
            let mut both = row[0] & active;
            while both != 0 {
                let bit = both.trailing_zeros();
                both &= both - 1;
                let rank = (row[0] & ((1u32 << bit) - 1)).count_ones();
                let at = (row[1] + rank) as usize * self.stride;
                for (d, x) in d.iter_mut().zip(&self.deltas[at..at + self.stride]) {
                    *d += x * weights[w * 32 + bit as usize];
                }
            }
        }
        (
            Vec3::from_slice(&d),
            Vec3::from_slice(&d[3..]),
            Vec4::from_slice(&d[6..]),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GeometryId, MaterialId, Scene, Transform, Vertex};

    fn random(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *seed as f32 / u32::MAX as f32
    }
    fn plain(n: usize) -> Geometry {
        let v = Vertex {
            position: [0.0; 3],
            normal: [0.0; 3],
            uv: [0.0; 2],
        };
        Geometry::new(vec![v; n], vec![0, 1, 2])
    }

    #[test]
    fn packed_targets_sum_like_the_dense_ones() {
        let s = &mut 5;
        for (count, density) in [
            (1, 1.0),
            (3, 0.5),
            (32, 0.2),
            (33, 0.9),
            (70, 0.05),
            (65, 0.0),
        ] {
            const N: usize = 41;
            let mut row = |on: bool, zero: bool| {
                (0..if on { N } else { 0 })
                    .map(|_| {
                        let live = !zero && random(s) < density;
                        [0; 4].map(|_| if live { random(s) - 0.5 } else { 0.0 })
                    })
                    .collect::<Vec<[f32; 4]>>()
            };
            let xyz = |v: Vec<[f32; 4]>| v.iter().map(|v| [v[0], v[1], v[2]]).collect::<Vec<_>>();
            let targets: Vec<_> = (0..count)
                .map(|i| MorphTarget {
                    position: xyz(row(true, false)),
                    normal: xyz(row(count % 2 == 1, i == 1)),
                    color: row(count == 33, false),
                })
                .collect();
            let mut g = plain(N);
            g.set_morph(&targets);
            let m = g.morph.as_ref().unwrap();
            assert_eq!(g.ext.len(), if count == 33 { N } else { 0 });
            for (i, t) in targets.iter().enumerate() {
                assert_eq!(&m.target(i), t, "{count} {i}");
            }
            let weights: Vec<f32> = (0..count)
                .map(|i| {
                    if i % 3 == 0 {
                        0.0
                    } else {
                        random(s) * 2.0 - 1.0
                    }
                })
                .collect();
            for v in 0..N {
                let mut want = [0.0f32; 10];
                for (t, w) in targets.iter().zip(&weights).filter(|(_, w)| **w != 0.0) {
                    let n = t.normal.get(v).copied().unwrap_or_default();
                    let c = t.color.get(v).copied().unwrap_or_default();
                    let d = t.position[v].iter().chain(&n).chain(&c);
                    want.iter_mut().zip(d).for_each(|(a, d)| *a += d * w);
                }
                let (p, n, c) = m.displace(v, &weights);
                assert_eq!(p.to_array(), want[..3]);
                assert_eq!(n.to_array(), want[3..6]);
                assert_eq!(c.to_array(), want[6..]);
                assert!(p.length() <= m.reach(&weights) * 1.0001);
            }
        }
    }

    /// Küre, shader'ın f32 toplamının yuvarlamasını da kapsar.
    #[test]
    fn reach_covers_rounding() {
        for (x, d, w, count) in [
            (1.0f32, 7e-8f32, 1.0f32, 64),
            (0.0, 1e-25, 1e25, 1),
            (1e4, 0.3, 0.7, 200),
        ] {
            let mut g = plain(3);
            for v in &mut g.vertices {
                v.position[0] = x;
            }
            let position = vec![[d, 0.0, 0.0]; 3];
            let target = MorphTarget {
                position,
                ..Default::default()
            };
            g.set_morph(&vec![target; count]);
            let moved = (0..count).fold(x, |p, _| p + d * w);
            let far = f64::from(moved) - f64::from(x);
            let reach = g.morph.as_ref().unwrap().reach(&vec![w; count]);
            assert!(f64::from(reach) >= far, "{x} {d}: {reach} < {far}");
            assert!(
                f64::from(reach) <= far * 1.02 + 1e-3,
                "{x} {d}: {reach} > {far}"
            );
            assert_eq!(g.morph.as_ref().unwrap().reach(&vec![0.0; count]), 0.0);
        }
    }

    #[test]
    fn weights_follow_their_node() {
        let mut scene = Scene::new();
        let ids: Vec<_> = (0..6)
            .map(|_| scene.add_mesh(None, Transform::default(), GeometryId(0), MaterialId(0)))
            .collect();
        for (i, &id) in ids.iter().enumerate() {
            scene
                .set_morph_weights(id, i % 2, &[i as f32 + 1.0])
                .unwrap();
        }
        assert_eq!(scene.morph_version(), 0);
        scene.update();
        assert_eq!(
            (scene.morph_version(), scene.changed_morphs()),
            (1, &ids[..])
        );
        // Aynı değer değişiklik sayılmaz.
        scene.set_morph_weights(ids[3], 0, &[0.0, 4.0]).unwrap();
        scene.update();
        assert_eq!(scene.morph_version(), 1);
        scene.remove(ids[1]).unwrap();
        scene.remove(ids[5]).unwrap();
        assert_eq!(scene.morph_weights(ids[1]), &[]);
        assert!(scene.set_morph_weights(ids[1], 0, &[1.0]).is_err());
        let new = scene.add_group(None, Transform::default());
        assert_eq!(scene.morph_weights(new), &[]);
        assert_eq!(scene.morph_weights(ids[3]), &[0.0, 4.0]);
        assert_eq!(scene.morph_weights(ids[4]), &[5.0]);
        scene
            .set_morph_weights(ids[4], 2, &[f32::NAN, 7.0])
            .unwrap();
        scene.update();
        assert_eq!(scene.morph_weights(ids[4]), &[5.0, 0.0, 0.0, 7.0]);
        assert_eq!(
            (scene.morph_version(), scene.changed_morphs()),
            (2, &ids[4..5])
        );
    }
}
