@vertex
fn skinned(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) slot: u32, skin: Weights) -> Plain {
    let w = deform(slot,skin);
    return projected(p, direction(w,n), slot, w);
}

@vertex
fn skinned_uv(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) slot: u32,
              @location(3) uv: vec2f, skin: Weights) -> Varyings {
    let w = deform(slot,skin);
    var v = expand(projected(p, direction(w,n), slot, w));
    v.uv = uv;
    return v;
}

@vertex
fn skinned_ext(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) slot: u32,
               @location(3) uv: vec2f, @location(4) tangent: vec4f,
               @location(5) color: vec4f, @location(6) uv1: vec2f, skin: Weights) -> Varyings {
    let w = deform(slot,skin);
    let v = projected(p, direction(w,n), slot, w);
    let t = (frame.view * vec4f(direction(w,tangent.xyz),0)).xyz;
    let unit = t * inverseSqrt(max(dot(t,t),1e-30));
    return extended(v, uv, vec4f(unit,tangent.w), color, uv1);
}
