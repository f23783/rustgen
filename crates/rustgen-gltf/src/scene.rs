use crate::{
    DecodedImage, Document, Error, Loaded,
    geometry::{self, Attributes},
    invalid,
    material::Textures,
};
use glam::{Affine3A, Mat4, Quat, Vec3};
use gltf::{camera::Projection, khr_lights_punctual::Kind, mesh::Mode};
use rustgen_core::{GeometryId, Light, MaterialId, PerspectiveCamera, Scene, Transform};
use std::collections::HashMap;

fn local(node: &gltf::Node<'_>) -> Result<Transform, Error> {
    let (scale, rotation, position) = match node.transform() {
        gltf::scene::Transform::Matrix { matrix } => {
            let m = Affine3A::from_mat4(Mat4::from_cols_array_2d(&matrix));
            if !m.is_finite() || m.matrix3.determinant() == 0. {
                return Err(invalid("Ayrıştırılamayan düğüm matrisi"));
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
        return Err(invalid("Düğüm dönüşümü"));
    }
    Ok(Transform {
        position,
        rotation,
        scale,
    })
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
                    self.warnings.push("Ortografik kamera atlandı".into())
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
                Kind::Spot { .. } => self.warnings.push("Spot ışık atlandı".into()),
            }
        }
    }
}

struct Node {
    index: usize,
    parent: Option<usize>,
    local: Transform,
    mesh: Option<usize>,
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
        return Err(Error::Image("Görüntü sayısı".into()));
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
            return Err(invalid("Döngü veya birden fazla ebeveyn"));
        }
        let local = local(&node)?;
        let world = parent_world
            * Affine3A::from_scale_rotation_translation(
                local.scale,
                local.rotation,
                local.position,
            );
        if !world.is_finite() {
            return Err(invalid("Dünya matrisi"));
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
                objects.warnings.push(format!("{:?} atlandı", p.mode()));
                continue;
            }
            if p.morph_targets().next().is_some() {
                objects.warnings.push("Morph hedefleri atlandı".into());
            }
            let key = (
                p.mode().as_gl_enum(),
                p.indices().map(|a| a.index()),
                p.attributes()
                    .map(|(s, a)| (s, a.index()))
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
        meshes.insert(mesh.index(), built);
    }

    // Tek mesh binlerce düğümden kullanıldığında oluşacak çocukları da
    // sahneye yazmadan önce sınırla.
    let mut remaining = 1usize << 20;
    for n in &order {
        let children = n
            .mesh
            .map(|i| &meshes[&i])
            .filter(|m| m.group)
            .map_or(0, |m| m.parts.len());
        remaining = remaining
            .checked_sub(1 + children)
            .ok_or_else(|| invalid("Düğüm sayısı"))?;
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
    for n in order {
        let parent = n.parent.and_then(|i| nodes[i]).or(Some(root));
        let mesh = n.mesh.map(|i| &meshes[&i]);
        let id = if let Some(m) = mesh
            && !m.group
            && let &[(g, mat)] = m.parts.as_slice()
        {
            scene.add_mesh(parent, n.local, g, mat)
        } else {
            let id = scene.add_group(parent, n.local);
            if let Some(m) = mesh {
                for &(g, mat) in &m.parts {
                    scene.add_mesh(Some(id), Transform::default(), g, mat);
                }
            }
            id
        };
        nodes[n.index] = Some(id);
    }
    Ok(Loaded {
        root,
        nodes,
        node_names: model.nodes().map(|n| n.name().map(str::to_owned)).collect(),
        material_names,
        light_nodes: objects.light_nodes,
        cameras: objects.cameras,
        camera_nodes: objects.camera_nodes,
        warnings: objects.warnings,
    })
}
