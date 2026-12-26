struct Screen {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn screen(@builtin(vertex_index) i: u32) -> Screen {
    let p = array(vec2f(-1,-1), vec2f(-1,3), vec2f(3,-1))[i];
    return Screen(vec4f(p, 0, 1), p * vec2f(0.5, -0.5) + 0.5);
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;

@fragment
fn mip(input: Screen) -> @location(0) vec4f {
    return textureSample(source, linear, input.uv);
}

@group(0) @binding(2) var<uniform> frame: Frame;

@fragment
fn resolve(input: Screen) -> @location(0) vec4f {
    let color = textureLoad(source, vec2i(input.position.xy), 0);
    return vec4f(display_color(color.rgb), color.a);
}
