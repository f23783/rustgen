use crate::{
    DecodedImage, Document, Error, Loaded,
    geometry::{self, Attributes},
    invalid,
    material::Textures,
};
use glam::{Affine3A, Mat4, Quat, Vec3};
use gltf::{camera::Projection, khr_lights_punctual::Kind, mesh::Mode};
use rustgen_core::{
    GeometryId, Light, MaterialId, PerspectiveCamera, Scene, Skin, SkinId, Transform,
};
use std::collections::HashMap;

fn local(node: &gltf::Node<'_>) -> Result<Transform, Error> {
    let (scale, rotation, position) = match node.transform() {
        gltf::scene::Transform::Matrix { matrix } => {
            let m = Affine3A::from_mat4(Mat4::from_cols_array_2d(&matrix));
            if !m.is_finite() || m.matrix3.determinant() == 0. {
                return Err(invalid("node matrix cannot be decomposed"));
            }
            m.to_scale_rotation_translation()
        }
        gltf::scene::Transform::Decomposed {
            translation,
            rotation,
            scale,
        } => (
            Vec3::from(scale),
            Quat::from_array(rotation),
            Vec3::from(translation),
        ),
    };
    let rotation = rotation.normalize();
    if !position.is_finite() || !scale.is_finite() || !rotation.is_normalized() {
        return Err(invalid("node transform"));
    }
    Ok(Transform {
        position,
        rotation,
        scale,
    })
}

fn inverse_bind(skin: &gltf::Skin<'_>, views: &[&[u8]]) -> Result<Option<Vec<Affine3A>>, Error> {
    let Some(a) = skin.inverse_bind_matrices() else {
        return Ok(None);
    };
    let values = geometry::floats(&a, views, gltf::accessor::Dimensions::Mat4)?;
    let matrices = values.as_chunks::<16>().0.iter();
    let matrices = matrices.map(|m| Affine3A::from_mat4(Mat4::from_cols_array(m)));
    Ok(Some(matrices.collect()))
}

#[derive(Default)]
struct Objects {
    lights: Vec<Light>,
    light_nodes: Vec<usize>,
    cameras: Vec<PerspectiveCamera>,
    camera_nodes: Vec<usize>,
    warnings: Vec<String>,
}

impl Objects {
    fn collect(&mut self, node: &gltf::Node<'_>, world: Affine3A) {
        let position = Vec3::from(world.translation);
        let z = world
            .transform_vector3(Vec3::Z)
            .try_normalize()
            .unwrap_or(Vec3::Z);
        if let Some(camera) = node.camera() {
            match camera.projection() {
                Projection::Orthographic(_) => {
                    self.warnings.push("orthographic camera skipped".into())
                }
                Projection::Perspective(p) => {
                    let mut camera = PerspectiveCamera::new(
                        p.yfov().to_degrees(),
                        p.aspect_ratio().unwrap_or(1.),
                        p.znear(),
                        p.zfar().unwrap_or(2e6),
                    );
                    camera.position = position;
                    camera.target = position - z;
                    camera.up = world
                        .transform_vector3(Vec3::Y)
                        .try_normalize()
                        .unwrap_or(Vec3::Y);
                    self.cameras.push(camera);
                    self.camera_nodes.push(node.index());
                }
            }
        }
        if let Some(light) = node.light() {
            let color = Vec3::from(light.color());
            let intensity = light.intensity();
            if !matches!(light.kind(), Kind::Spot { .. }) {
                self.light_nodes.push(node.index());
            }
            match light.kind() {
                Kind::Point => self.lights.push(Light::Point {
                    color,
                    intensity,
                    position,
                    distance: light.range().unwrap_or(0.),
                    decay: 2.,
                    shadow: None,
                }),
                // Çekirdek, ışığın geliş yönünün tersini bekler.
                Kind::Directional => self.lights.push(Light::Directional {
                    color,
                    intensity,
                    direction: z,
                    shadow: None,
                }),
                Kind::Spot { .. } => self.warnings.push("spot light skipped".into()),
            }
        }
    }
}

struct Node<'a> {
    index: usize,
    parent: Option<usize>,
    local: Transform,
    mesh: Option<usize>,
    skin: Option<usize>,
    weights: &'a [f32],
}

#[derive(Default)]
struct Mesh {
    group: bool,
    parts: Vec<(GeometryId, MaterialId)>,
}

pub(super) fn instantiate(
    doc: &Document,
    scene: &mut Scene,
    images: Vec<DecodedImage>,
) -> Result<Loaded, Error> {
    if images.len() != doc.images.len() {
        return Err(Error::Image("image count".into()));
    }
    let mut textures = Textures::new(scene.textures().len(), images)?;
    let model = &doc.model;
    let views = geometry::views(model, &doc.buffers)?;
    let mut objects = Objects {
        warnings: doc.warnings.clone(),
        ..Default::default()
    };
    let mut seen = vec![false; model.nodes().len()];
    let mut order = Vec::new();
    let mut meshes = HashMap::new();
    let mut geometries = Vec::new();
    let mut materials = Vec::new();
    let mut material_names = Vec::new();
    let mut geometry_ids = HashMap::new();
    let mut material_ids = HashMap::new();
    let mut budget = 256usize << 20;
    let mut stack = Vec::new();
    if let Some(active) = model.default_scene().or_else(|| model.scenes().next()) {
        stack.extend(active.nodes().map(|n| (n, None, Affine3A::IDENTITY)));
        stack.reverse();
    }
    while let Some((node, parent, parent_world)) = stack.pop() {
        let index = node.index();
        if std::mem::replace(&mut seen[index], true) {
            return Err(invalid("cycle or more than one parent"));
        }
        let local = local(&node)?;
        let world = parent_world
            * Affine3A::from_scale_rotation_translation(
                local.scale,
                local.rotation,
                local.position,
            );
        if !world.is_finite() {
            return Err(invalid("world matrix"));
        }
        objects.collect(&node, world);
        let start = stack.len();
        stack.extend(node.children().map(|n| (n, Some(index), world)));
        stack[start..].reverse();
        order.push(Node {
            index,
            parent,
            local,
            mesh: node.mesh().map(|m| m.index()),
            skin: node.skin().map(|s| s.index()),
            weights: node
                .weights()
                .or_else(|| node.mesh()?.weights())
                .unwrap_or_default(),
        });
        let Some(mesh) = node.mesh() else { continue };
        if meshes.contains_key(&mesh.index()) {
            continue;
        }
        let mut built = Mesh {
            group: mesh.primitives().len() > 1,
            ..Default::default()
        };
        for p in mesh.primitives() {
            if !matches!(
                p.mode(),
                Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan
            ) {
                objects.warnings.push(format!("{:?} skipped", p.mode()));
                continue;
            }
            let key = (
                p.mode().as_gl_enum(),
                p.indices().map(|a| a.index()),
                p.attributes()
                    .map(|(s, a)| (s, a.index()))
                    .collect::<Vec<_>>(),
                p.morph_targets()
                    .map(|t| [t.positions(), t.normals()].map(|a| a.map(|a| a.index())))
                    .collect::<Vec<_>>(),
            );
            let geometry = if let Some(&id) = geometry_ids.get(&key) {
                id
            } else {
                let id = GeometryId((scene.geometries().len() + geometries.len()) as u32);
                geometries.push(geometry::build(&p, &views, &mut budget)?);
                geometry_ids.insert(key, id);
                id
            };
            let attr = Attributes::of(&p);
            let material = *material_ids
                .entry((p.material().index(), attr))
                .or_insert_with(|| {
                    let id = MaterialId((scene.materials().len() + materials.len()) as u32);
                    materials.push(textures.material(p.material(), attr, &doc.transforms));
                    material_names.push(p.material().name().map(str::to_owned));
                    id
                });
            built.parts.push((geometry, material));
        }
        let mut counts = mesh.primitives().map(|p| p.morph_targets().len());
        let first = counts.next();
        if counts.any(|n| Some(n) != first) {
            let w = "mesh primitives have different numbers of morph targets";
            objects.warnings.push(w.into());
        }
        meshes.insert(mesh.index(), built);
    }

    let mut skins = Vec::new();
    for skin in model.skins() {
        let joints: Vec<_> = skin.joints().map(|n| n.index()).collect();
        let inverse_bind = match inverse_bind(&skin, &views)? {
            Some(m) if m.len() >= joints.len() => m,
            Some(_) => return Err(invalid("inverseBindMatrices count")),
            None => vec![Affine3A::IDENTITY; joints.len()],
        };
        skins.push((joints, inverse_bind));
    }
    for n in &order {
        let (Some(mesh), Some(skin)) = (n.mesh, n.skin) else {
            continue;
        };
        let count = skins[skin].0.len();
        for &(g, _) in &meshes[&mesh].parts {
            let g: &rustgen_core::Geometry = &geometries[g.0 as usize - scene.geometries().len()];
            if g.skin.is_empty() {
                let w = "JOINTS_0 and WEIGHTS_0 are missing, the skeleton was not applied";
                objects.warnings.push(w.into());
            }
            if g.skin
                .iter()
                .any(|v| v.joints.iter().any(|&j| usize::from(j) >= count))
            {
                return Err(invalid("bone index"));
            }
        }
    }

    // Tek mesh binlerce düğümden kullanıldığında oluşacak çocukları da
    // sahneye yazmadan önce sınırla.
    let mut remaining = 1usize << 20;
    let mut weights = 1usize << 25;
    for n in &order {
        let children = n
            .mesh
            .map(|i| &meshes[&i])
            .filter(|m| m.group)
            .map_or(0, |m| m.parts.len());
        remaining = remaining
            .checked_sub(1 + children)
            .ok_or_else(|| invalid("node count"))?;
        weights = n
            .weights
            .len()
            .checked_mul(1 + children)
            .and_then(|w| weights.checked_sub(w))
            .ok_or_else(|| invalid("morph weight count"))?;
    }

    // Bundan sonra dosya okunmaz. Kaynakları planlandıkları sırada ekle.
    for texture in textures.textures {
        scene.add_texture(texture);
    }
    for g in geometries {
        scene.add_geometry(g);
    }
    for m in materials {
        scene.add_material(m);
    }
    scene.lights.extend(objects.lights);
    let root = scene.add_group(None, Transform::default());
    let mut nodes = vec![None; seen.len()];
    let mut morph_nodes = Vec::new();
    let first_skin = scene.skins().len() as u32;
    let ids: Vec<_> = skins
        .iter()
        .map(|_| {
            scene.add_skin(Skin {
                joints: Vec::new(),
                inverse_bind: Vec::new(),
            })
        })
        .collect();
    for n in order {
        let parent = n.parent.and_then(|i| nodes[i]).or(Some(root));
        let mesh = n.mesh.map(|i| &meshes[&i]);
        let mut part = |scene: &mut Scene, id, g: GeometryId| {
            if let Some(m) = &scene.geometries()[g.0 as usize].morph {
                let weights = &n.weights[..n.weights.len().min(m.targets())];
                morph_nodes.push((n.index, id));
                let written = scene.set_morph_weights(id, 0, weights);
                written.expect("live node");
            }
            // Kemikler sonra gelebilir; iskelet bütün düğümler eklenince doldurulur.
            if let Some(i) = n.skin
                && !scene.geometries()[g.0 as usize].skin.is_empty()
            {
                let skin = SkinId(first_skin + i as u32);
                scene.set_mesh_skin(id, Some(skin)).expect("live node");
            }
        };
        let id = if let Some(m) = mesh
            && !m.group
            && let &[(g, mat)] = m.parts.as_slice()
        {
            let id = scene.add_mesh(parent, n.local, g, mat);
            part(scene, id, g);
            id
        } else {
            let id = scene.add_group(parent, n.local);
            if let Some(m) = mesh {
                for &(g, mat) in &m.parts {
                    let child = scene.add_mesh(Some(id), Transform::default(), g, mat);
                    part(scene, child, g);
                }
            }
            id
        };
        nodes[n.index] = Some(id);
    }
    for (&id, (joints, inverse_bind)) in ids.iter().zip(skins) {
        let skin = Skin {
            inverse_bind: inverse_bind[..joints.len()].to_vec(),
            joints: joints.into_iter().map(|i| nodes[i]).collect(),
        };
        scene.set_skin(id, skin);
    }
    Ok(Loaded {
        root,
        nodes,
        skins: ids,
        morph_nodes,
        node_names: model.nodes().map(|n| n.name().map(str::to_owned)).collect(),
        material_names,
        light_nodes: objects.light_nodes,
        cameras: objects.cameras,
        camera_nodes: objects.camera_nodes,
        warnings: objects.warnings,
    })
}
