use crate::{
    buffers::{Buffers, Upload, vertex_buffer},
    cache::{Changes, SceneCache},
    layout::Class,
};
use glam::{Vec3, Vec4};
use rustgen_core::{PerspectiveCamera, Scene};

#[derive(Clone, Copy)]
struct Item {
    z: f32,
    slot: u32,
    geometry: u32,
    class: Class,
}

pub struct Run {
    pub class: Class,
    pub geometry: u32,
    pub back: bool,
    pub start: u32,
    pub count: u32,
}

#[derive(Default)]
pub struct Transparent {
    camera: Option<(rustgen_core::Frustum, Vec4)>,
    items: Vec<Item>,
    ids: Vec<u32>,
    pub runs: Vec<Run>,
}

impl Transparent {
    pub fn count(&self) -> u32 {
        self.items.len() as u32
    }

    pub fn prepare(
        &mut self,
        scene: &Scene,
        camera: &PerspectiveCamera,
        cache: &SceneCache,
        changes: &Changes,
        b: &mut Buffers,
        upload: &mut Upload<'_>,
    ) {
        let slots = &cache.layout.transparent;
        if slots.is_empty() {
            self.camera = None;
            self.items.clear();
            self.runs.clear();
            return;
        }
        let frustum = camera.frustum();
        let depth = camera.view_projection().row(2);
        // Matching visibility and sort order also preserve the GPU instance list.
        if !changes.world && !changes.refresh && self.camera == Some((frustum, depth)) {
            return;
        }
        self.camera = Some((frustum, depth));
        self.items.clear();
        self.runs.clear();
        self.ids.clear();
        if b.skin.is_some() && changes.refresh {
            self.items.reserve(slots.len());
            self.ids.reserve(2 * slots.len());
            self.runs.reserve(2 * slots.len());
            vertex_buffer(upload.device, &mut b.sorted, slots.len() as u64 * 8);
        }
        let meshes = cache.skin.refs(scene);
        for &slot in slots {
            let mesh = meshes[slot as usize];
            let mut class = cache.classes[mesh.material as usize];
            class.variant.skin = mesh.visible > 1;
            let (center, radius) = if class.variant.skin {
                let skin = &scene.skins()[mesh.skin().unwrap().0 as usize];
                cache.skin.bounds(scene, mesh.geometry as usize, skin)
            } else {
                let [x, y, z] = scene.worlds()[slot as usize].rows.map(Vec4::from_array);
                let sphere = Vec4::from_array(scene.geometries()[mesh.geometry as usize].sphere);
                let p = sphere.with_w(1.);
                let center = Vec3::new(x.dot(p), y.dot(p), z.dot(p));
                let radius = sphere.w * (x * x + y * y + z * z).truncate().max_element().sqrt();
                (center, radius)
            };
            if frustum.intersects_sphere(center, radius) {
                self.items.push(Item {
                    z: depth.dot(center.extend(1.)),
                    slot,
                    geometry: mesh.geometry,
                    class,
                });
            }
        }
        if self.items.is_empty() {
            return;
        }
        // StandardDrawingPipeline uses clip z of the sphere center, without division by w.
        self.items.sort_unstable_by(|a, b| {
            b.z.partial_cmp(&a.z)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.slot.cmp(&b.slot))
        });
        // Renderer.renderObject (r188): a double-sided object draws its back faces and then
        // its front faces before the next object starts.
        for item in &self.items {
            for back in [true, false] {
                if back && !item.class.variant.double {
                    continue;
                }
                if let Some(last) = self.runs.last_mut()
                    && last.back == back
                    && last.geometry == item.geometry
                    && last.class == item.class
                {
                    last.count += 1;
                } else {
                    self.runs.push(Run {
                        class: item.class,
                        geometry: item.geometry,
                        back,
                        start: self.ids.len() as u32,
                        count: 1,
                    });
                }
                self.ids.push(item.slot);
            }
        }
        let sorted = vertex_buffer(upload.device, &mut b.sorted, self.ids.len() as u64 * 4);
        upload.write(sorted, 0, &self.ids);
    }
}
