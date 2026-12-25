// three.js r188 ShadowBaseNode override material (three-LICENSE).
@group(0) @binding(3) var<storage, read> materials: array<vec4f>;
@group(1) @binding(0) var color_map: texture_2d_array<f32>;
@group(1) @binding(1) var color_sampler: sampler;

fn project_shadow(p: vec3f, slot: u32) -> vec4f {
    let w = worlds[slot];
    let model = transpose(mat4x4f(w.x, w.y, w.z, vec4f(0,0,0,1)));
    return frame.projection * ((frame.view * model) * vec4f(p, 1));
}

@vertex
fn solid(@location(0) p: vec3f, @location(2) slot: u32) -> @builtin(position) vec4f {
    return project_shadow(p, slot);
}

struct Mask {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) material: u32,
}

@vertex
fn masked(@location(0) p: vec3f, @location(2) slot: u32, @location(3) uv: vec2f) -> Mask {
    return project_mask(p, slot, uv);
}

fn project_mask(p: vec3f, slot: u32, uv: vec2f) -> Mask {
    return Mask(project_shadow(p, slot), uv, meshes[slot].material);
}

@fragment
fn alpha_test(input: Mask) {
    let i = 4u * frame.material_count + 10u * input.material;
    let u = materials[i];
    let v = materials[i+1u];
    let p = vec3f(input.uv, 1);
    let uv = vec2f(dot(u.xyz, p), dot(v.xyz, p));
    let alpha = textureSample(color_map, color_sampler, uv, i32(u.w)).a;
    let cutoff = materials[2u * (frame.material_count + input.material) + 1u].x;
    if cutoff > 0.0 && alpha <= cutoff { discard; }
}

@vertex
fn clustered_solid(@builtin(vertex_index) id: u32) -> @builtin(position) vec4f {
    let v = corner(id);
    return project_shadow(v.position, v.node);
}

@vertex
fn clustered_masked(@builtin(vertex_index) id: u32) -> Mask {
    let v = corner(id);
    return project_mask(v.position, v.node, v.uv);
}

@vertex
fn clustered_masked_ext(@builtin(vertex_index) id: u32) -> Mask {
    let v = corner(id);
    return project_mask(v.position, v.node, extensions[v.index].uv1);
}
