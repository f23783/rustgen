use crate::{
    buffers::{Buffers, Upload, vertex_buffer},
    cache::{Changes, SceneCache},
    layout::Class,
};
use glam::{Vec3, Vec4};
use rustgen_core::{NONE, PerspectiveCamera, Scene};

#[derive(Clone, Copy)]
struct Item {
    z: f32,
    visible: bool,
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
    pub visible: u32,
}

#[derive(Default)]
pub struct Transparent {
    camera: Option<(rustgen_core::Frustum, Vec4)>,
    items: Vec<Item>,
    ids: Vec<u32>,
    pub runs: Vec<Run>,
    pub calls: usize,
    visible: u32,
    offsets: Vec<(usize, usize)>,
    dirty: Vec<usize>,
}

impl Transparent {
    pub fn count(&self) -> u32 {
        self.visible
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
            self.visible = 0;
            self.calls = 0;
            self.camera = None;
            self.items.clear();
            self.runs.clear();
            return;
        }
        let frustum = camera.frustum();
        let depth = camera.view_projection().row(2);
        if !changes.world && !changes.refresh && self.camera == Some((frustum, depth)) {
            if changes.morph
                && let Some(morph) = &b.morph
            {
                self.dirty.clear();
                for &slot in &morph.dirty {
                    let (run, index) = self.offsets[slot];
                    if run == usize::MAX {
                        continue;
                    }
                    let (center, radius) = bounds(scene, cache, slot, morph.reach(slot));
                    let visible = frustum.intersects_sphere(center, radius);
                    if visible == (self.ids[index] != NONE) {
                        continue;
                    }
                    let faces = 1 + usize::from(self.runs[run].class.variant.double);
                    self.visible = self.visible - u32::from(!visible) + u32::from(visible);
                    for face in 0..faces {
                        let r = &mut self.runs[run + face];
                        self.calls -= usize::from(r.visible != 0);
                        r.visible = r.visible - u32::from(!visible) + u32::from(visible);
                        self.calls += usize::from(r.visible != 0);
                        self.ids[index + face] = if visible { slot as u32 } else { NONE };
                        self.dirty.push(index + face);
                    }
                }
                self.dirty.sort_unstable();
                upload.ranges(
                    b.sorted.as_ref().unwrap(),
                    &self.ids,
                    self.dirty.iter().map(|&i| i..i + 1),
                );
            }
            return;
        }
        self.visible = 0;
        self.calls = 0;
        self.offsets.clear();
        if b.morph.is_some() {
            self.offsets.resize(scene.len(), (usize::MAX, 0));
            self.dirty.clear();
            self.dirty.reserve(2 * slots.len());
        }
        self.camera = Some((frustum, depth));
        self.items.clear();
        self.runs.clear();
        self.ids.clear();
        if (b.morph.is_some() || b.skin.is_some()) && changes.refresh {
            self.items.reserve(slots.len());
            self.ids.reserve(2 * slots.len());
            self.runs.reserve(2 * slots.len());
            vertex_buffer(upload.device, &mut b.sorted, slots.len() as u64 * 8);
        }
        let meshes = cache.skin.refs(scene);
        for &slot in slots {
            let mesh = meshes[slot as usize];
            let mut class = cache.classes[mesh.material as usize];
            class.variant.morph = scene.geometries()[mesh.geometry as usize].morph.is_some();
            let reach = b.morph.as_ref().map_or(0., |m| m.reach(slot as usize));
            class.variant.skin = mesh.visible > 1;
            let (center, radius) = bounds(scene, cache, slot as usize, reach);
            let visible = frustum.intersects_sphere(center, radius);
            if visible || class.variant.morph {
                // Enlarging differently scaled joint spheres can shift their union's center.
                let center = if class.variant.skin && reach != 0. {
                    bounds(scene, cache, slot as usize, 0.).0
                } else {
                    center
                };
                self.visible += u32::from(visible);
                self.items.push(Item {
                    visible,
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
                        visible: 0,
                    });
                }
                // Keep a stable slot in depth order for each morph, even while culled.
                if item.class.variant.morph && (back || !item.class.variant.double) {
                    self.offsets[item.slot as usize] = (self.runs.len() - 1, self.ids.len());
                }
                self.runs.last_mut().unwrap().visible += u32::from(item.visible);
                self.ids.push(if item.visible { item.slot } else { NONE });
            }
        }
        self.calls = self.runs.iter().filter(|r| r.visible != 0).count();
        let sorted = vertex_buffer(upload.device, &mut b.sorted, self.ids.len() as u64 * 4);
        upload.write(sorted, 0, &self.ids);
    }
}

fn bounds(scene: &Scene, cache: &SceneCache, slot: usize, reach: f32) -> (Vec3, f32) {
    let mesh = cache.skin.refs(scene)[slot];
    if mesh.visible > 1 {
        let skin = &scene.skins()[mesh.skin().unwrap().0 as usize];
        cache
            .skin
            .bounds(scene, mesh.geometry as usize, skin, reach)
    } else {
        let [x, y, z] = scene.worlds()[slot].rows.map(Vec4::from_array);
        let sphere = Vec4::from_array(scene.geometries()[mesh.geometry as usize].sphere);
        let p = sphere.with_w(1.);
        let center = Vec3::new(x.dot(p), y.dot(p), z.dot(p));
        let radius = (sphere.w + reach) * (x * x + y * y + z * z).truncate().max_element().sqrt();
        (center, radius)
    }
}
