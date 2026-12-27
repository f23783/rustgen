use super::*;

struct Random(u64);
impl Random {
    fn pick(&mut self, upper: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 32) as usize % upper
    }
    fn transform(&mut self) -> Transform {
        let mut value = || self.pick(2001) as f32 * 0.001 - 1.;
        Transform {
            position: Vec3::new(value(), value(), value()) * 5.,
            rotation: Quat::from_rotation_x(value())
                * Quat::from_rotation_y(value())
                * Quat::from_rotation_z(value()),
            scale: Vec3::ONE + Vec3::new(value(), value(), value()) * 0.25,
        }
    }
}

// Referans dizisinde indisler ekleme sırasındadır, slotlar değişse bile sabit kalır.
struct Node {
    id: NodeId,
    parent: Option<usize>,
    local: Transform,
    visible: bool,
    dirty: bool,
    geometry: u32,
}

fn under(nodes: &[Node], i: usize, root: usize) -> bool {
    i == root || nodes[i].parent.is_some_and(|p| under(nodes, p, root))
}

fn reference(nodes: &[Node], i: usize) -> (Affine3A, bool, bool) {
    let node = &nodes[i];
    let t = node.local;
    let local = Affine3A::from_scale_rotation_translation(t.scale, t.rotation, t.position);
    if let Some(p) = node.parent {
        let (world, visible, dirty) = reference(nodes, p);
        (world * local, visible && node.visible, dirty || node.dirty)
    } else {
        (local, node.visible, node.dirty)
    }
}

fn check_update(scene: &mut Scene, nodes: &mut [Node], live: &[usize]) {
    let before = scene.worlds().to_vec();
    let capacity = scene.ranges.capacity();
    let stats = scene.update();
    assert_eq!(scene.ranges.capacity(), capacity);
    assert_eq!(scene.len(), live.len());
    assert_eq!(scene.mesh_refs().len(), live.len());
    assert_eq!(scene.worlds().len(), live.len());
    let mut expected_ops = 0;
    for &i in live {
        let node = &nodes[i];
        let slot = scene.slot(node.id).unwrap();
        let parent = node
            .parent
            .map(|p| scene.slot(nodes[p].id).unwrap() as u32)
            .unwrap_or(NONE);
        assert!(parent == NONE || (parent as usize) < slot);
        assert_eq!(scene.slots[slot].parent, parent);
        assert_eq!(scene.slots[slot].index, node.id.index);
        assert_eq!(scene.transform(node.id), &node.local);
        let (world, visible, dirty) = reference(nodes, i);
        assert_eq!(scene.mesh_refs()[slot].visible, visible as u32);
        assert_eq!(scene.mesh_refs()[slot].geometry, node.geometry);
        let actual = scene.world(node.id).to_cols_array();
        for (a, b) in actual.into_iter().zip(world.to_cols_array()) {
            assert!(
                (a - b).abs() <= 1e-3 * b.abs().max(1.),
                "slot {slot}: {a} != {b}"
            );
        }
        expected_ops += dirty as usize;
        if dirty || before[slot] != scene.worlds()[slot] {
            assert!(
                scene
                    .dirty_ranges()
                    .iter()
                    .any(|r| r.contains(&(slot as u32)))
            );
        }
    }
    assert_eq!(stats.recomputed, expected_ops);
    assert_eq!(scene.dirty_count, 0);
    assert!(!scene.dirty.iter().any(|&d| d));
    for (i, r) in scene.dirty_ranges().iter().enumerate() {
        assert!(r.start < r.end && r.end as usize <= live.len());
        if i > 0 {
            assert!(r.start >= scene.dirty_ranges()[i - 1].end + 64);
        }
    }
    for &i in live {
        nodes[i].dirty = false;
    }
}

#[test]
fn random_forest_12000_operations() {
    let mut rng = Random(0xa57a_c0de);
    let mut scene = Scene::new();
    let g = scene.add_geometry(Geometry::cuboid(1., 2., 3.));
    let m = scene.add_material(Material::standard(Vec3::ONE));
    let mut nodes: Vec<Node> = Vec::new();
    let mut live: Vec<usize> = Vec::new();
    let mut stale = Vec::new();
    for _ in 0..12000 {
        let op = if live.is_empty() { 0 } else { rng.pick(100) };
        let parent = if live.is_empty() || rng.pick(4) == 0 {
            None
        } else {
            Some(live[rng.pick(live.len())])
        };
        let parent_id = parent.map(|p| nodes[p].id);
        if op < 35 {
            let local = rng.transform();
            let (id, geometry) = if rng.pick(2) == 0 {
                (scene.add_group(parent_id, local), NONE)
            } else {
                (scene.add_mesh(parent_id, local, g, m), g.0)
            };
            live.push(nodes.len());
            nodes.push(Node {
                id,
                parent,
                local,
                visible: true,
                dirty: true,
                geometry,
            });
        } else {
            let i = live[rng.pick(live.len())];
            let id = nodes[i].id;
            match op {
                35..=47 => {
                    let count = live.len();
                    live.retain(|&k| {
                        if under(&nodes, k, i) {
                            stale.push(nodes[k].id);
                            assert!(scene.contains(nodes[k].id));
                            false
                        } else {
                            true
                        }
                    });
                    assert_eq!(scene.remove(id), Ok(count - live.len()));
                    assert!(!scene.contains(id));
                }
                48..=63 => {
                    let result = scene.set_parent(id, parent_id);
                    if parent.is_some_and(|p| under(&nodes, p, i)) {
                        assert_eq!(result, Err(SceneError::Cycle));
                    } else {
                        result.unwrap();
                        nodes[i].dirty |= nodes[i].parent != parent;
                        nodes[i].parent = parent;
                    }
                }
                64..=74 => {
                    nodes[i].visible = !nodes[i].visible;
                    scene.set_visible(id, nodes[i].visible).unwrap();
                }
                75..=89 => {
                    nodes[i].local = rng.transform();
                    nodes[i].dirty = true;
                    *scene.transform_mut(id) = nodes[i].local;
                }
                _ => check_update(&mut scene, &mut nodes, &live),
            }
        }
        if !stale.is_empty() {
            let id = stale[rng.pick(stale.len())];
            assert!(!scene.contains(id));
            assert_eq!(scene.set_visible(id, true), Err(SceneError::StaleNode));
            assert_eq!(scene.set_parent(id, None), Err(SceneError::StaleNode));
            assert_eq!(scene.remove(id), Err(SceneError::StaleNode));
            if let Some(&i) = live.first() {
                assert_eq!(
                    scene.set_parent(nodes[i].id, Some(id)),
                    Err(SceneError::StaleNode)
                );
            }
        }
    }
    check_update(&mut scene, &mut nodes, &live);
    assert!(stale.iter().all(|&id| !scene.contains(id)));
}

#[test]
fn ranges_merge_only_gaps_below_64() {
    let mut scene = Scene::new();
    assert_eq!(scene.update().recomputed, 0);
    let ids: Vec<_> = (0..195)
        .map(|_| scene.add_group(None, Transform::default()))
        .collect();
    assert_eq!(scene.update().recomputed, 195);
    scene.update_each(&[ids[0], ids[64], ids[129], ids[129], ids[194]], |i, t| {
        t.position.x = i as f32
    });
    assert_eq!(scene.world(ids[129]), Affine3A::IDENTITY);
    assert_eq!(scene.update().recomputed, 4);
    assert_eq!(scene.dirty_ranges(), &[0..65, 129..130, 194..195]);
    assert_eq!(scene.worlds()[129].rows[0][3], 3.);
    // Boş update sürümü artırmaz; çizilmemiş son aralıklar durur.
    let version = scene.world_version();
    assert_eq!(scene.update().recomputed, 0);
    assert_eq!(scene.world_version(), version);
    assert_eq!(scene.dirty_ranges(), &[0..65, 129..130, 194..195]);
    // Slotlar kayınca eski aralıklar silinir.
    scene.remove(ids[0]).unwrap();
    assert!(scene.dirty_ranges().is_empty());
}

#[test]
fn stable_depth_order_visibility_and_generation() {
    let mut s = Scene::new();
    let t = Transform::at(Vec3::X);
    let a = s.add_group(None, t);
    let b = s.add_group(Some(a), t);
    let c = s.add_group(None, t);
    let d = s.add_group(Some(c), t);
    let e = s.add_group(Some(c), t);
    let f = s.add_group(None, t);
    s.update();
    let v = s.structure_version();
    s.set_visible(c, false).unwrap();
    s.set_parent(a, Some(d)).unwrap();
    assert_eq!(s.structure_version(), v + 2);
    assert_eq!(
        [c, f, d, e, a, b].map(|id| s.slot(id).unwrap()),
        [0, 1, 2, 3, 4, 5]
    );
    assert_eq!(s.update().recomputed, 2);
    assert_eq!(
        s.mesh_refs().iter().map(|m| m.visible).collect::<Vec<_>>(),
        [0, 1, 0, 0, 0, 0]
    );
    assert_eq!(s.worlds()[5].rows[0][3], 4.);
    assert_eq!(s.set_parent(c, Some(b)), Err(SceneError::Cycle));
    s.set_parent(a, Some(f)).unwrap();
    assert_eq!(s.remove(c), Ok(3));
    assert_eq!(s.update().recomputed, 2);
    assert_eq!(s.mesh_refs()[2].visible, 1);
    assert_eq!(s.worlds()[2].rows[0][3], 3.);
    for _ in 0..3 {
        s.add_group(None, t);
    }
    for old in [c, d, e] {
        assert!(!s.contains(old));
        assert_eq!(s.remove(old), Err(SceneError::StaleNode));
    }
}

#[test]
fn deep_chain_propagates_and_compacts() {
    let mut scene = Scene::with_capacity(100_000);
    let t = Transform::at(Vec3::Y);
    let root = scene.add_group(None, t);
    let mut leaf = root;
    for _ in 1..100_000 {
        leaf = scene.add_group(Some(leaf), t);
    }
    scene.update();
    scene.transform_mut(root).position.y += 2.;
    assert_eq!(scene.update().recomputed, 100_000);
    assert_eq!(scene.worlds()[99_999].rows[1][3], 100_002.);
    assert_eq!(scene.set_parent(root, Some(leaf)), Err(SceneError::Cycle));
    scene
        .set_parents(&[(root, Some(leaf)), (leaf, None)])
        .unwrap();
    assert_eq!(scene.update().recomputed, 100_000);
    assert_eq!(scene.worlds()[99_999].rows[1][3], 100_002.);
    scene.transform_mut(leaf).scale = Vec3::ZERO;
    assert_eq!(scene.remove_many(&[root, leaf], |_| {}), Ok(100_000));
    assert!(scene.is_empty());
    assert_eq!(scene.update().recomputed, 0);
    assert!(scene.dirty_ranges().is_empty());
}

#[test]
fn visibility_without_transform_updates() {
    let mut s = Scene::new();
    let a = s.add_group(None, Transform::default());
    let b = s.add_group(Some(a), Transform::default());
    s.update();
    let world = s.world_version();
    s.set_visible(a, false).unwrap();
    assert_eq!(s.mesh_refs()[1].visible, 1);
    assert_eq!(s.update().recomputed, 0);
    assert_eq!(s.mesh_refs()[1].visible, 0);
    s.set_visible(a, true).unwrap();
    s.set_visible(b, false).unwrap();
    assert_eq!(s.update().recomputed, 0);
    assert_eq!(s.mesh_refs()[0].visible, 1);
    assert_eq!(s.mesh_refs()[1].visible, 0);
    assert_eq!(s.world_version(), world);
}

#[test]
fn random_batches_match_forest() {
    let mut rng = Random(0xaba5_117a);
    for _ in 0..400 {
        let mut scene = Scene::new();
        let mut nodes: Vec<Node> = vec![];
        let n = 10 + rng.pick(100);
        for i in 0..n {
            let parent = (i > 0 && rng.pick(5) != 0).then(|| rng.pick(i));
            let local = rng.transform();
            let id = scene.add_mesh(
                parent.map(|p| nodes[p].id),
                local,
                GeometryId(i as u32),
                MaterialId(0),
            );
            scene.set_shadow(id, i & 1 != 0, i & 2 != 0).unwrap();
            nodes.push(Node {
                id,
                parent,
                local,
                visible: true,
                dirty: false,
                geometry: i as u32,
            });
        }
        scene.update();
        let mut parents: Vec<_> = nodes.iter().map(|node| node.parent).collect();
        let mut moves = vec![];
        for _ in 0..=rng.pick(n) {
            let i = rng.pick(n);
            let p = (rng.pick(4) != 0).then(|| rng.pick(n));
            parents[i] = p;
            moves.push((nodes[i].id, p.map(|j| nodes[j].id)));
            nodes[i].visible = rng.pick(3) != 0;
            scene.set_visible(nodes[i].id, nodes[i].visible).unwrap();
        }
        let cycle = (0..n).any(|i| {
            let mut p = Some(i);
            for _ in 0..n {
                p = p.and_then(|j| parents[j]);
            }
            p.is_some()
        });
        let v = scene.structure_version();
        let result = scene.set_parents(&moves);
        if cycle {
            assert_eq!(result, Err(SceneError::Cycle));
            assert_eq!(scene.structure_version(), v);
        } else {
            result.unwrap();
            for (node, p) in nodes.iter_mut().zip(parents) {
                node.dirty = node.parent != p;
                node.parent = p;
            }
        }
        let roots: Vec<_> = (0..=rng.pick(8)).map(|_| rng.pick(n)).collect();
        let ids: Vec<_> = roots.iter().map(|&i| nodes[i].id).collect();
        let mut live = vec![];
        let mut expected = vec![];
        for i in 0..n {
            if roots.iter().any(|&r| under(&nodes, i, r)) {
                expected.push(nodes[i].id);
            } else {
                live.push(i);
            }
        }
        let mut removed = vec![];
        assert_eq!(
            scene.remove_many(&ids, |id| removed.push(id)),
            Ok(expected.len())
        );
        removed.sort_by_key(|id| id.index);
        assert_eq!(removed, expected);
        assert!(scene.dirty_ranges().is_empty());
        assert_eq!(
            scene.dirty_count,
            live.iter().filter(|&&i| nodes[i].dirty).count()
        );
        check_update(&mut scene, &mut nodes, &live);
        for i in live {
            let slot = scene.slot(nodes[i].id).unwrap();
            assert_eq!(scene.mesh_refs()[slot].flags, i as u32 & 3);
        }
        scene.add_group(None, Transform::default());
        assert!(removed.iter().all(|&id| !scene.contains(id)));
    }
}

#[test]
fn final_parents_and_atomic_errors() {
    let mut s = Scene::new();
    let t = Transform::at(Vec3::X);
    let a = s.add_group(None, t);
    let b = s.add_group(Some(a), t);
    let stale = s.add_group(None, t);
    s.remove(stale).unwrap();
    s.update();
    s.set_parents(&[(a, Some(b)), (b, Some(b)), (b, None)])
        .unwrap();
    assert!(s.dirty_ranges().is_empty());
    assert_eq!(s.update().recomputed, 2);
    assert_eq!(s.world(a).translation.x, 2.);
    let v = s.structure_version();
    let ranges = s.dirty_ranges().to_vec();
    s.set_parents(&[(a, None), (a, Some(b))]).unwrap();
    assert_eq!(
        s.set_parents(&[(a, None), (b, Some(a)), (a, Some(b))]),
        Err(SceneError::Cycle)
    );
    assert_eq!(
        s.set_parents(&[(a, None), (b, Some(stale))]),
        Err(SceneError::StaleNode)
    );
    assert_eq!(
        s.set_parents(&[(a, None), (stale, None)]),
        Err(SceneError::StaleNode)
    );
    assert_eq!(
        s.remove_many(&[a, stale], |_| panic!()),
        Err(SceneError::StaleNode)
    );
    assert_eq!(s.structure_version(), v);
    assert_eq!(s.dirty_ranges(), ranges);
    assert_eq!(s.update().recomputed, 0);
    let mut removed = vec![];
    assert_eq!(s.remove_many(&[a, b, b], |id| removed.push(id)), Ok(2));
    assert_eq!(removed, [b, a]);
}

#[test]
fn replace_resources_and_mesh() {
    let mut s = Scene::new();
    let plane = std::sync::Arc::new(Geometry::plane(1., 1., 1, 1));
    let g = s.add_geometry(plane.clone());
    let t = s.add_texture(Texture::new(1, 1, vec![0; 4], false));
    let id = s.add_group(None, Transform::default());
    let v = s.structure_version();
    s.set_geometry(g, Geometry::new(vec![], vec![]));
    assert_eq!(s.geometry_version(), 2);
    assert_eq!(s.structure_version(), v + 1);
    s.set_geometry(g, plane.clone());
    assert!(std::sync::Arc::ptr_eq(&s.geometries()[0], &plane));
    s.set_texture(t, Texture::new(2, 1, vec![255; 8], true));
    assert_eq!(s.textures()[0].width, 2);
    assert_eq!(s.texture_version(), 2);
    for _ in 0..2 {
        s.set_mesh(id, g, MaterialId(5)).unwrap();
    }
    assert_eq!(s.structure_version(), v + 3);
    s.set_mesh(id, GeometryId(NONE), MaterialId(NONE)).unwrap();
    s.update();
    assert_eq!(s.mesh_refs()[0].geometry, NONE);
    s.remove(id).unwrap();
    assert_eq!(s.set_mesh(id, g, MaterialId(0)), Err(SceneError::StaleNode));
}

#[test]
fn skin_handles_survive_reordering_and_slot_reuse() {
    assert_eq!(size_of::<MeshRef>(), 16);
    let mut s = Scene::new();
    let mut random = Random(42);
    let mut meshes = Vec::new();
    for i in 0..80 {
        let mesh = s.add_mesh(None, random.transform(), GeometryId(i), MaterialId(0));
        let joint = s.add_group(None, random.transform());
        let skin = s.add_skin(Skin {
            joints: vec![Some(joint), None],
            inverse_bind: vec![Affine3A::IDENTITY; 2],
        });
        let version = s.structure_version();
        s.set_mesh_skin(mesh, Some(skin)).unwrap();
        assert_eq!(s.structure_version(), version + 1);
        s.set_shadow(mesh, true, true).unwrap();
        s.set_mesh(mesh, GeometryId(1), MaterialId(2)).unwrap();
        meshes.push((mesh, joint, skin));
    }
    assert_eq!(s.skin_version(), 80);
    for _ in 0..60 {
        let i = random.pick(meshes.len());
        let (mesh, joint, _) = meshes[i];
        let parent = s.add_group(None, random.transform());
        s.set_parent(mesh, Some(parent)).unwrap();
        if s.contains(joint) {
            s.set_parent(joint, Some(parent)).unwrap();
        }
        let j = random.pick(meshes.len());
        let (removed, bone, _) = meshes[j];
        if random.pick(2) == 0 && s.contains(bone) {
            s.remove(bone).unwrap();
            let new = s.add_group(None, random.transform());
            assert_eq!(new.index(), bone.index());
            assert!(!s.contains(bone));
        } else {
            s.remove(removed).unwrap();
            meshes.swap_remove(j);
            assert_eq!(s.mesh_skin(removed), None);
            assert_eq!(s.set_mesh_skin(removed, None), Err(SceneError::StaleNode));
        }
        s.update();
        for &(mesh, joint, skin) in &meshes {
            assert_eq!(s.mesh_skin(mesh), Some(skin));
            assert_eq!(
                s.mesh_refs()[s.slot(mesh).unwrap()].flags & 3,
                CAST | RECEIVE
            );
            assert_eq!(s.skins()[skin.0 as usize].joints, [Some(joint), None]);
        }
    }
    let (mesh, _, id) = meshes[0];
    s.set_skin(
        id,
        Skin {
            joints: vec![],
            inverse_bind: vec![],
        },
    );
    assert_eq!(s.skin_version(), 81);
    assert_eq!(s.mesh_skin(mesh), Some(id));
    s.set_mesh_skin(mesh, None).unwrap();
    assert_eq!(s.mesh_skin(mesh), None);
    assert_eq!(s.mesh_refs()[s.slot(mesh).unwrap()].flags, CAST | RECEIVE);
}
