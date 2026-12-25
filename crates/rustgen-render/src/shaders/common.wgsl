struct Frame {
    view: mat4x4f,
    projection: mat4x4f,
    planes: array<vec4f, 6>,
    nodes: u32,
    light_count: u32,
    encode_srgb: u32,
    material_count: u32,
}

struct World {
    x: vec4f,
    y: vec4f,
    z: vec4f,
}

struct MeshRef {
    geometry: u32,
    material: u32,
    visible: u32,
    flags: u32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> worlds: array<World>;
@group(0) @binding(2) var<storage, read> meshes: array<MeshRef>;

fn transform(w: World, position: vec3f) -> vec3f {
    let p = vec4f(position, 1.0);
    return vec3f(dot(w.x, p), dot(w.y, p), dot(w.z, p));
}

struct ClusterItem {
    node: u32,
    vertex: u32,
    triangle: u32,
    index: u32,
    count: u32,
}
