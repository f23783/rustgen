// three.js r188 ShadowNode, ShadowFilterNode, PointShadowNode and
// PostProcessingUtils (three-LICENSE). One record per light.
struct Shadow {
    matrix: mat4x4f,
    bias: f32,
    normal_bias: f32,
    radius: f32,
    intensity: f32,
    near: f32,
    far: f32,
    size: f32,
    layer: i32,
}

@group(0) @binding(7) var<storage, read> shadows: array<Shadow>;
@group(0) @binding(8) var directional_maps: texture_depth_2d_array;
@group(0) @binding(9) var point_maps: texture_depth_cube_array;
@group(0) @binding(10) var shadow_sampler: sampler_comparison;

fn vogel(i: u32, phi: f32) -> vec2f {
    let r = sqrt((f32(i) + 0.5) / 5.0);
    let theta = f32(i) * 2.399963229728653 + phi;
    return vec2f(cos(theta), sin(theta)) * r;
}

fn directional_pcf(s: Shadow, position: vec3f, phi: f32) -> f32 {
    let clip = s.matrix * vec4f(position, 1);
    let uv = vec2f(0.5, -0.5) * (clip.xy / clip.w) + 0.5;
    let depth = clip.z / clip.w + s.bias;
    if any(uv < vec2f(0)) || any(uv > vec2f(1)) || depth > 1.0 { return 1.0; }
    let scale = s.size / f32(textureDimensions(directional_maps).x);
    let half_texel = vec2f(0.5 / s.size);
    var sum = 0.0;
    for (var i = 0u; i < 5u; i++) {
        let tap = uv + vogel(i, phi) * (s.radius * (1.0 / s.size));
        let coord = clamp(tap, half_texel, vec2f(1) - half_texel) * scale;
        sum += textureSampleCompareLevel(directional_maps, shadow_sampler, coord, s.layer, depth);
    }
    return sum * 0.2;
}

fn major_axis(v: vec3f) -> f32 {
    let a = abs(v);
    return max(a.x, max(a.y, a.z));
}

fn point_pcf(s: Shadow, delta: vec3f, phi: f32) -> f32 {
    let z = major_axis(delta);
    if z < s.near || z > s.far { return 1.0; }
    let dir = normalize(delta);
    let axis = select(vec3f(1,0,0), vec3f(0,1,0), abs(dir.x) > abs(dir.z));
    let tangent = normalize(cross(dir, axis));
    let bitangent = cross(dir, tangent);
    let range = s.far - s.near;
    let a = s.far / range + s.bias;
    let b = -(s.near * s.far) / (range * length(delta));
    var sum = 0.0;
    for (var i = 0u; i < 5u; i++) {
        let tap = vogel(i, phi);
        let d = dir + (tangent * tap.x + bitangent * tap.y) * (s.radius / s.size);
        let depth = a + b / major_axis(d);
        sum += textureSampleCompareLevel(point_maps, shadow_sampler, vec3f(-d.x, d.yz), s.layer, depth);
    }
    return sum * 0.2;
}

fn shadow_factor(i: u32, light: Light, world: vec3f, n: vec3f, pixel: vec2f) -> f32 {
    let s = shadows[i];
    if s.size == 0.0 { return 1.0; }
    let phi = fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715)))) * 6.28318530718;
    let normal_world = normalize((vec4f(n, 0) * frame.view).xyz);
    let position = world + normal_world * s.normal_bias;
    var factor: f32;
    if light.kind == 2u {
        factor = point_pcf(s, position - light.vector, phi);
    } else {
        factor = directional_pcf(s, position, phi);
    }
    return mix(1.0, factor, s.intensity);
}
