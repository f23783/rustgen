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

fn encode_color(linear: vec3f, a: f32) -> vec4f {
    // WebGPURenderer uses a HalfFloatType framebuffer before its output pass.
    // Clamp to its largest value: infinity would turn into NaN in the tone curves.
    let c = clamp(linear, vec3f(0.0), vec3f(65504.0));
    let rgb = vec3f(unpack2x16float(pack2x16float(c.rg)), unpack2x16float(pack2x16float(c.bb)).x);
    if frame.direct != 0u { return vec4f(display_color(rgb), a); }
    return vec4f(rgb, a);
}
