//! CPU side of the cluster path: geometries drawn only a few times are cut into
//! small triangle clusters, so one indirect draw per class replaces one per geometry.
//! Measurements behind the constants: bench/deney/RAPOR.md.

use crate::layout::Layout;
use bytemuck::{Pod, Zeroable};
use rustgen_core::{Geometry, MeshRef, NONE, Vertex, VertexExt};
use std::{borrow::Borrow, ops::Range};

/// Workgroup size: one invocation writes one triangle.
pub const TRIANGLES: usize = 128;
/// A GPU index is `item << 8 | local vertex`.
pub const VERTICES: usize = 256;
/// Item numbers have the remaining 24 bits.
pub const MAX_ITEMS: usize = 1 << 24;
/// Above this many triangles (instances × triangles) one instanced draw is cheaper.
/// Measured break-even: 700 to 1400, with 352-triangle spheres on one GPU.
pub const LIMIT: u64 = 1000;
/// Below this many small groups the extra compute pass is not worth it. An estimate.
pub const MIN_GROUPS: usize = 200;

/// One cluster of one node, as read by the compute shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq, Eq)]
pub struct Item {
    pub node: u32,
    /// First vertex in `Clusters::vertices`.
    pub vertex: u32,
    /// First triangle in `Clusters::triangles`.
    pub triangle: u32,
    /// First index this cluster writes. Fixed, so draw order never depends on the GPU
    /// schedule; culled clusters write degenerate triangles here.
    pub index: u32,
    /// Triangles, 1..=128.
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cluster {
    vertex: u32,
    triangle: u32,
    count: u32,
}

/// Element ranges to upload after `Clusters::ensure`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub vertices: Range<usize>,
    pub ext: Range<usize>,
    pub triangles: Range<usize>,
}

/// Cluster geometry indexed by id. Replacements invalidate the cache.
#[derive(Default)]
pub struct Clusters {
    /// Copied per cluster, contiguous and in first-use order.
    pub vertices: Vec<Vertex>,
    /// Empty until requested, then as long as `vertices`.
    pub ext: Vec<VertexExt>,
    /// Three 8-bit local vertices per triangle, first corner lowest.
    pub triangles: Vec<u32>,
    clusters: Vec<Cluster>,
    ranges: Vec<Option<Range<usize>>>,
    /// Source geometry and vertex of each copy, to add `ext` later.
    sources: Vec<(u32, u32)>,
}

impl Clusters {
    /// Adds missing geometries. Existing data never moves. Requesting `ext` for the
    /// first time also fills it for geometries added before.
    pub fn ensure(
        &mut self,
        geometries: &[impl Borrow<Geometry>],
        ids: impl IntoIterator<Item = u32>,
        ext: bool,
    ) -> Added {
        let (vertices, triangles) = (self.vertices.len(), self.triangles.len());
        let old_ext = self.ext.len();
        self.ranges.resize(geometries.len(), None);
        // Position of the latest copy of each source vertex. Copies from before
        // the open cluster lie below its first vertex, so nothing is ever reset.
        let mut copies = Vec::new();
        for id in ids {
            if self.ranges[id as usize].is_none() {
                self.add(id, geometries[id as usize].borrow(), &mut copies);
            }
        }
        if ext || old_ext != 0 {
            self.ext
                .extend(self.sources[old_ext..].iter().map(|&(g, v)| {
                    let ext = &geometries[g as usize].borrow().ext;
                    ext.get(v as usize).copied().unwrap_or_default()
                }));
        }
        Added {
            vertices: vertices..self.vertices.len(),
            ext: old_ext..self.ext.len(),
            triangles: triangles..self.triangles.len(),
        }
    }

    // Greedy split in index order. Degenerate triangles cover no pixels and are
    // dropped, as are triangles with out-of-range indices and an incomplete tail.
    fn add(&mut self, id: u32, g: &Geometry, copies: &mut Vec<u32>) {
        let first = self.clusters.len();
        copies.clear();
        copies.resize(g.vertices.len(), NONE);
        let mut open: Option<Cluster> = None;
        for &corners in g.indices.as_chunks::<3>().0 {
            let [a, b, c] = corners;
            if a == b || b == c || a == c || a.max(b).max(c) as usize >= g.vertices.len() {
                continue;
            }
            let fits = |cluster: &Cluster| {
                let is_new = |&v: &u32| {
                    let copy = copies[v as usize];
                    copy == NONE || copy < cluster.vertex
                };
                let used = self.vertices.len() - cluster.vertex as usize;
                let new = corners.iter().filter(|v| is_new(v)).count();
                (cluster.count as usize) < TRIANGLES && used + new <= VERTICES
            };
            let mut cluster = match open.take() {
                Some(cluster) if fits(&cluster) => cluster,
                full => {
                    self.clusters.extend(full);
                    Cluster {
                        vertex: self.vertices.len() as u32,
                        triangle: self.triangles.len() as u32,
                        count: 0,
                    }
                }
            };
            let mut packed = 0;
            for (shift, v) in [(0, a), (8, b), (16, c)] {
                let copy = &mut copies[v as usize];
                if *copy == NONE || *copy < cluster.vertex {
                    *copy = self.vertices.len() as u32;
                    self.vertices.push(g.vertices[v as usize]);
                    self.sources.push((id, v));
                }
                packed |= (*copy - cluster.vertex) << shift;
            }
            self.triangles.push(packed);
            cluster.count += 1;
            open = Some(cluster);
        }
        self.clusters.extend(open);
        self.ranges[id as usize] = Some(first..self.clusters.len());
    }

    /// Call when geometry ids may refer to different geometries.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn get(&self, geometry: u32) -> &[Cluster] {
        let range = self.ranges.get(geometry as usize).cloned().flatten();
        &self.clusters[range.expect("geometry must be passed to ensure first")]
    }
}

/// Which draw groups use clusters. Both slices are per group; `triangles` is per instance.
pub fn select(instances: &[u32], triangles: &[u32]) -> Vec<bool> {
    let small = |(&n, &t): (&u32, &u32)| (1..=LIMIT).contains(&(u64::from(n) * u64::from(t)));
    let mut chosen: Vec<_> = instances.iter().zip(triangles).map(small).collect();
    if chosen.iter().filter(|&&c| c).count() < MIN_GROUPS {
        chosen.fill(false);
    }
    chosen
}

/// One indirect draw: a slice of the generated index buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassSlice {
    /// Value from `Layout::variants`: selects the pipeline and maps.
    pub key: usize,
    /// First index. The slice always holds `3 * triangles` indices.
    pub first_index: u32,
    pub triangles: u32,
}

#[derive(Debug, Default)]
pub struct Items {
    /// Ordered by geometry, which keeps vertex reads local.
    pub items: Vec<Item>,
    pub classes: Vec<ClassSlice>,
}

/// Lists the clusters of every node in the chosen groups. `chosen` is per group of
/// `layout`, whose geometries must be in `clusters`. Linear, without comparison sorts.
/// `None` when the clusters or indices would overflow; draw everything instanced then.
pub fn items(
    layout: &Layout,
    meshes: &[MeshRef],
    chosen: &[bool],
    clusters: &Clusters,
) -> Option<Items> {
    let groups = layout.variants.len();
    let nodes = || {
        let batches = layout.node_batch.iter().zip(meshes).enumerate();
        batches.filter(|(_, (g, _))| **g != NONE && chosen[**g as usize])
    };
    let mut geometry = vec![NONE; groups];
    let mut instances = vec![0u64; groups];
    for (_, (&g, mesh)) in nodes() {
        geometry[g as usize] = mesh.geometry;
        instances[g as usize] += 1;
    }

    // Counting sort of the chosen groups by geometry.
    let used = || (0..groups).filter(|&g| instances[g] != 0);
    let mut starts = vec![0u32; clusters.ranges.len() + 1];
    for g in used() {
        starts[geometry[g] as usize + 1] += 1;
    }
    for i in 1..starts.len() {
        starts[i] += starts[i - 1];
    }
    let mut order = vec![0; used().count()];
    for g in used() {
        let at = &mut starts[geometry[g] as usize];
        order[*at as usize] = g;
        *at += 1;
    }

    let mut classes: Vec<ClassSlice> = Vec::new();
    let mut class_of_key = vec![
        NONE;
        layout
            .variants
            .iter()
            .filter(|k| **k & crate::layout::DEFORM == 0)
            .max()
            .map_or(0, |k| k + 1)
    ];
    let mut class = vec![0; groups];
    let mut cursor = vec![0usize; groups];
    let mut index = vec![0u32; groups];
    let mut totals: Vec<u64> = Vec::new();
    let mut len = 0u64;
    for g in order {
        let parts = clusters.get(geometry[g]);
        if parts.is_empty() {
            continue;
        }
        let key = layout.variants[g];
        let id = &mut class_of_key[key];
        if *id == NONE {
            *id = classes.len() as u32;
            classes.push(ClassSlice {
                key,
                first_index: 0,
                triangles: 0,
            });
            totals.push(0);
        }
        class[g] = *id;
        cursor[g] = len as usize;
        len += instances[g] * parts.len() as u64;
        // Relative to the class slice until the slices are placed. Overflow is refused below.
        index[g] = (totals[*id as usize] * 3) as u32;
        totals[*id as usize] +=
            instances[g] * parts.iter().map(|c| u64::from(c.count)).sum::<u64>();
    }
    let indices = totals.iter().sum::<u64>() * 3;
    if len > MAX_ITEMS as u64 || classes.len() > MAX_ITEMS || indices > u64::from(u32::MAX) {
        return None;
    }
    let mut first_index = 0;
    for (slice, &total) in classes.iter_mut().zip(&totals) {
        slice.first_index = first_index;
        slice.triangles = total as u32;
        first_index += 3 * slice.triangles;
    }

    for g in used() {
        if let Some(slice) = classes.get(class[g] as usize) {
            index[g] += slice.first_index;
        }
    }

    let mut items = vec![Item::zeroed(); len as usize];
    for (node, (&g, mesh)) in nodes() {
        let g = g as usize;
        let parts = clusters.get(mesh.geometry);
        let out = &mut items[cursor[g]..][..parts.len()];
        cursor[g] += parts.len();
        for (item, c) in out.iter_mut().zip(parts) {
            *item = Item {
                node: node as u32,
                vertex: c.vertex,
                triangle: c.triangle,
                index: index[g],
                count: c.count,
            };
            index[g] += 3 * c.count;
        }
    }
    Some(Items { items, classes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::BLEND;
    use std::collections::HashMap;
    use wgpu::util::DrawIndexedIndirectArgs as Draw;

    struct Rng(u32);
    impl Rng {
        fn below(&mut self, n: u32) -> u32 {
            self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
            ((u64::from(self.0) * u64::from(n)) >> 32) as u32
        }
    }

    // Unique uv per vertex, so equal values mean the same source vertex.
    fn tagged(mut g: Geometry) -> Geometry {
        for (i, v) in g.vertices.iter_mut().enumerate() {
            v.uv = [i as f32, 0.];
        }
        g
    }

    fn soup(vertices: u32, indices: Vec<u32>) -> Geometry {
        tagged(Geometry::new(
            vec![Vertex::zeroed(); vertices as usize],
            indices,
        ))
    }

    fn random(vertices: u32, indices: u32, seed: u32) -> Geometry {
        let mut r = Rng(seed);
        soup(vertices, (0..indices).map(|_| r.below(vertices)).collect())
    }

    fn shapes() -> Vec<Geometry> {
        let mut all = vec![
            Geometry::cuboid(1., 2., 3.),
            Geometry::sphere(1., 64, 48),
            Geometry::cone(1., 2., 40),
            Geometry::torus(1., 0.3, 24, 48),
            Geometry::plane(1., 1., 50, 50),
        ];
        all = all.into_iter().map(tagged).collect();
        all.push(random(1000, 9000, 1));
        all.push(random(5, 3000, 2)); // mostly degenerate
        all.push(random(100_000, 30_000, 3));
        all.push(soup(3000, (0..3000).collect())); // no shared vertices
        all.push(soup(0, vec![]));
        all.push(soup(3, vec![0, 1, 2, 0])); // incomplete tail
        all.push(soup(4, vec![1, 1, 2, 3, 3, 3])); // only degenerate
        all.push(soup(3, vec![0, 1, 7, 2, 1, 0])); // out of range
        all
    }

    fn expected(g: &Geometry) -> Vec<[Vertex; 3]> {
        let n = g.vertices.len() as u32;
        let good = |t: &&[u32; 3]| {
            t[0] != t[1] && t[1] != t[2] && t[0] != t[2] && t.iter().all(|&i| i < n)
        };
        let triangles = g.indices.as_chunks::<3>().0.iter().filter(good);
        triangles
            .map(|t| t.map(|i| g.vertices[i as usize]))
            .collect()
    }

    fn unpack(c: &Clusters, vertex: u32, triangle: u32, count: u32) -> Vec<[Vertex; 3]> {
        c.triangles[triangle as usize..][..count as usize]
            .iter()
            .map(|t| [0, 8, 16].map(|s| c.vertices[(vertex + (t >> s & 255)) as usize]))
            .collect()
    }

    #[test]
    fn clusters_rebuild_every_triangle_in_order() {
        let shapes = shapes();
        let mut c = Clusters::default();
        c.ensure(&shapes, 0..shapes.len() as u32, false);
        let mut vertices = 0;
        for (id, g) in shapes.iter().enumerate() {
            let parts = c.get(id as u32);
            let mut out = vec![];
            for (k, p) in parts.iter().enumerate() {
                assert_eq!(p.vertex as usize, vertices, "contiguous vertices");
                let all = c.clusters.iter().map(|p| p.vertex as usize);
                let next = all.filter(|&v| v > vertices).min();
                let end = next.unwrap_or(c.vertices.len());
                assert!((1..=TRIANGLES as u32).contains(&p.count), "shape {id}/{k}");
                assert!(end - vertices <= VERTICES, "shape {id}/{k}");
                let tags = c.vertices[vertices..end].iter().map(|v| v.uv[0] as u32);
                let unique: std::collections::HashSet<_> = tags.collect();
                assert_eq!(unique.len(), end - vertices, "no vertex copied twice");
                vertices = end;
                out.extend(unpack(&c, p.vertex, p.triangle, p.count));
            }
            assert_eq!(out, expected(g), "shape {id}");
        }
        assert_eq!(vertices, c.vertices.len());
    }

    #[test]
    fn vertex_limit_closes_clusters() {
        // 85 unshared triangles use 255 vertices; an 86th does not fit.
        let mut c = Clusters::default();
        c.ensure(&[soup(3000, (0..3000).collect())], [0], false);
        let counts: Vec<_> = c.get(0).iter().map(|p| p.count).collect();
        assert_eq!(counts, [vec![85; 11], vec![65]].concat());
        // A fan fills all 256 local vertices when the triangle limit allows it.
        let mut indices: Vec<u32> = (0..255).collect();
        indices.extend([0, 1, 255, 0, 1, 256]);
        c.clear();
        c.ensure(&[soup(257, indices)], [0], false);
        let counts: Vec<_> = c.get(0).iter().map(|p| p.count).collect();
        assert_eq!(counts, [86, 1]);
        assert_eq!(c.triangles[85] >> 16, 255);
    }

    #[test]
    fn ensure_appends_and_reports_new_ranges() {
        let shapes = shapes();
        let mut c = Clusters::default();
        let first = c.ensure(&shapes, [1, 3, 1], false);
        assert_eq!(first.vertices, 0..c.vertices.len());
        assert_eq!(first.ext, 0..0);
        let (v, t) = (c.vertices.clone(), c.triangles.clone());
        let old = [c.get(1).to_vec(), c.get(3).to_vec()];
        let none = c.ensure(&shapes, [3, 1], false);
        assert!(none.vertices.is_empty() && none.triangles.is_empty());
        let next = c.ensure(&shapes, [0, 3, 4], false);
        assert_eq!(next.vertices, v.len()..c.vertices.len());
        assert_eq!(next.triangles, t.len()..c.triangles.len());
        assert_eq!(c.vertices[..v.len()], v);
        assert_eq!(c.triangles[..t.len()], t);
        assert_eq!([c.get(1).to_vec(), c.get(3).to_vec()], old);
        c.clear();
        assert_eq!(c.ensure(&shapes, [1, 3], false), first);
        assert_eq!((c.vertices, c.triangles), (v, t));
    }

    #[test]
    fn ext_is_filled_late_and_defaults() {
        let mut shapes = shapes();
        shapes[1].ext = (0..shapes[1].vertices.len())
            .map(|i| VertexExt {
                uv1: [i as f32, 1.],
                ..Default::default()
            })
            .collect();
        let mut c = Clusters::default();
        c.ensure(&shapes, [0, 1], false);
        assert!(c.ext.is_empty());
        let added = c.ensure(&shapes, [], true);
        assert!(added.vertices.is_empty());
        assert_eq!(added.ext, 0..c.vertices.len());
        let split = c.get(1)[0].vertex as usize;
        assert!(c.ext[..split].iter().all(|e| *e == VertexExt::default()));
        for (v, e) in c.vertices[split..].iter().zip(&c.ext[split..]) {
            assert_eq!(e.uv1, [v.uv[0], 1.]);
        }
        // Once present, ext stays as long as vertices.
        let added = c.ensure(&shapes, [2], false);
        assert_eq!(added.ext, added.vertices);
        assert_eq!(c.ext.len(), c.vertices.len());
    }

    #[test]
    fn select_needs_small_and_many_groups() {
        let n = MIN_GROUPS;
        assert!(select(&vec![1; n - 1], &vec![10; n - 1]).iter().all(|c| !c));
        let mut instances = vec![2; n];
        let mut triangles = vec![500; n];
        instances.extend([2, 1, 0, u32::MAX]);
        triangles.extend([501, 0, 9, u32::MAX]);
        let chosen = select(&instances, &triangles);
        assert!(chosen[..n].iter().all(|&c| c));
        assert_eq!(chosen[n..], [false; 4]);
        assert!(select(&[], &[]).is_empty());
    }

    fn scene(nodes: u32, geometries: u32, keys: &[usize]) -> (Vec<MeshRef>, Layout) {
        let mut r = Rng(9);
        let meshes: Vec<_> = (0..nodes)
            .map(|_| MeshRef {
                geometry: if r.below(20) == 0 {
                    NONE
                } else {
                    r.below(geometries)
                },
                material: r.below(keys.len() as u32),
                visible: u32::from(r.below(10) != 0),
                flags: 0,
            })
            .collect();
        let mut layout = Layout::default();
        layout.rebuild(&meshes, keys, &vec![Draw::default(); geometries as usize]);
        (meshes, layout)
    }

    #[test]
    fn items_cover_chosen_nodes_once_with_disjoint_slices() {
        let shapes = shapes();
        let (meshes, layout) = scene(500, shapes.len() as u32, &[4, 0, 2, BLEND | 1]);
        let mut r = Rng(5);
        let chosen: Vec<_> = layout.draws.iter().map(|_| r.below(3) != 0).collect();
        let mut c = Clusters::default();
        // Reverse order: item order must follow geometry ids, not cluster storage.
        c.ensure(&shapes, (0..shapes.len() as u32).rev(), false);
        let out = items(&layout, &meshes, &chosen, &c).unwrap();

        let mut drawn: HashMap<u32, Vec<[Vertex; 3]>> = HashMap::new();
        let mut totals = vec![0; out.classes.len()];
        let mut ends: Vec<_> = out.classes.iter().map(|c| c.first_index).collect();
        for i in &out.items {
            let count = i.count;
            let class = out.classes.partition_point(|c| c.first_index <= i.index) - 1;
            // Slots are gapless and in item order.
            assert_eq!(i.index, ends[class]);
            ends[class] += 3 * count;
            totals[class] += count;
            let group = layout.node_batch[i.node as usize] as usize;
            assert_eq!(out.classes[class].key, layout.variants[group]);
            let triangles = unpack(&c, i.vertex, i.triangle, count);
            drawn.entry(i.node).or_default().extend(triangles);
        }
        for (node, (mesh, &g)) in meshes.iter().zip(&layout.node_batch).enumerate() {
            let want = if g != NONE && chosen[g as usize] {
                expected(&shapes[mesh.geometry as usize])
            } else {
                vec![]
            };
            let got = drawn.remove(&(node as u32)).unwrap_or_default();
            assert_eq!(got, want, "node {node}");
        }
        let order = out.items.iter().map(|i| meshes[i.node as usize].geometry);
        assert!(order.is_sorted());
        let mut next = 0;
        for (slice, total) in out.classes.iter().zip(totals) {
            assert_eq!((slice.first_index, slice.triangles), (next, total));
            next += 3 * total;
        }
        assert_eq!(out.classes.len(), 3);
    }

    #[test]
    fn items_accept_empty_input() {
        let shapes = shapes();
        let mut c = Clusters::default();
        assert_eq!(c.ensure(&[] as &[Geometry], [], true).vertices, 0..0);
        let empty = items(&Layout::default(), &[], &[], &c).unwrap();
        assert!(empty.items.is_empty() && empty.classes.is_empty());
        let (meshes, layout) = scene(50, shapes.len() as u32, &[0]);
        let out = items(&layout, &meshes, &vec![false; layout.draws.len()], &c).unwrap();
        assert!(out.items.is_empty() && out.classes.is_empty());
        // A geometry without drawable triangles adds neither items nor a class.
        let (meshes, layout) = scene(50, 1, &[0]);
        c.ensure(&shapes[11..12], [0], false);
        let out = items(&layout, &meshes, &[true], &c).unwrap();
        assert!(out.items.is_empty() && out.classes.is_empty());
    }

    #[test]
    fn too_many_items_are_refused() {
        let n = MAX_ITEMS / 11 + 1;
        let mesh = MeshRef {
            geometry: 0,
            material: 0,
            visible: 1,
            flags: 0,
        };
        let meshes = vec![mesh; n];
        let mut layout = Layout::default();
        layout.rebuild(&meshes, &[0], &[Draw::default()]);
        let mut c = Clusters::default();
        c.ensure(&[soup(2805, (0..2805).collect())], [0], false);
        assert_eq!(c.get(0).len(), 11);
        assert!(items(&layout, &meshes, &[true], &c).is_none());
    }

    /// cargo test --release -- --ignored --nocapture build_time
    #[test]
    #[ignore = "measurement"]
    fn build_time() {
        let time = |name: &str, g: Vec<Geometry>| {
            let mut runs: Vec<_> = (0..7)
                .map(|_| {
                    let mut c = Clusters::default();
                    let t = std::time::Instant::now();
                    c.ensure(&g, 0..g.len() as u32, true);
                    let ms = t.elapsed().as_secs_f64() * 1e3;
                    let copies = c.vertices.len() as f64;
                    let sources = g.iter().map(|g| g.vertices.len()).sum::<usize>() as f64;
                    (ms, c.triangles.len(), c.clusters.len(), copies / sources)
                })
                .collect();
            runs.sort_by(|a, b| a.0.total_cmp(&b.0));
            println!(
                "{name}: min {:.1} median {:.1} ms, {:?}",
                runs[0].0, runs[3].0, runs[3]
            );
        };
        for n in [177, 354, 708] {
            let g = tagged(Geometry::plane(1., 1., n, n));
            time(&format!("grid {} triangles", 2 * n * n), vec![g]);
        }
        time("random 1M triangles", vec![random(500_000, 3_000_000, 4)]);
        let many = (0..2000).map(|_| tagged(Geometry::sphere(1., 16, 14)));
        time("2000 spheres, 832k triangles", many.collect());

        let (meshes, layout) = scene(20_000, 10_000, &[0, 1, 2]);
        let g: Vec<_> = (0..10_000).map(|_| Geometry::sphere(1., 16, 12)).collect();
        let mut c = Clusters::default();
        c.ensure(&g, 0..10_000, false);
        let chosen = vec![true; layout.draws.len()];
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let out = items(&layout, &meshes, &chosen, &c).unwrap();
            let ms = t.elapsed().as_secs_f64() * 1e3;
            println!("items: {ms:.2} ms, 20k nodes, {} items", out.items.len());
        }
    }
}
