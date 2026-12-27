@vertex
fn skinned_solid(@location(0) p: vec3f, @location(2) slot: u32, skin: Weights) -> @builtin(position) vec4f {
    return project_shadow(p, deform(slot,skin));
}

@vertex
fn skinned_masked(@location(0) p: vec3f, @location(2) slot: u32, @location(3) uv: vec2f, skin: Weights) -> Mask {
    return Mask(project_shadow(p, deform(slot,skin)), uv, meshes[slot].material);
}
