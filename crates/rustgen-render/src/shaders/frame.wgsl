struct Frame {
    view: mat4x4f,
    projection: mat4x4f,
    planes: array<vec4f, 6>,
    nodes: u32,
    light_count: u32,
    encode_srgb: u32,
    material_count: u32,
    // Draws write display colors; otherwise a fullscreen pass converts them.
    direct: u32,
    tone_mapping: u32,
    exposure: f32,
}

// Curves from three.js r188 nodes/display/ToneMappingFunctions.js. The cases are its
// constants. Keep in step with rustgen-core/src/tone.rs, which maps the clear color.
fn tone_map(color: vec3f) -> vec3f {
    // The bound keeps squares in the curves finite; every curve is white long before it.
    let c = clamp(color * frame.exposure, vec3f(0.0), vec3f(1e9));
    switch frame.tone_mapping {
        case 1u: { return saturate(c); }
        case 2u: { return saturate(c / (c + 1.0)); }
        case 3u: {
            let x = max(c - 0.004, vec3f(0.0));
            return pow(x * (6.2*x + 0.5) / (x * (6.2*x + 1.7) + 0.06), vec3f(2.2));
        }
        case 4u: { return aces(c); }
        case 6u: { return agx(c); }
        case 7u: { return neutral(c); }
        default: { return color; }
    }
}

// Row vectors: ACES matrices are written by rows, as in the source.
fn aces(color: vec3f) -> vec3f {
    let c = color / 0.6 * mat3x3f(
        0.59719, 0.35458, 0.04823, 0.07600, 0.90834, 0.01566, 0.02840, 0.13383, 0.83777);
    let fit = (c * (c + 0.0245786) - 0.000090537) / (c * (0.983729*c + 0.4329510) + 0.238081);
    return saturate(fit * mat3x3f(
        1.60475, -0.53108, -0.07367, -0.10208, 1.10813, -0.00605, -0.00327, -0.07276, 1.07602));
}

fn agx(color: vec3f) -> vec3f {
    let wide = mat3x3f(
        0.6274, 0.0691, 0.0164, 0.3293, 0.9195, 0.0880, 0.0433, 0.0113, 0.8956) * color;
    let inset = mat3x3f(
        0.856627153315983, 0.137318972929847, 0.11189821299995,
        0.0951212405381588, 0.761241990602591, 0.0767994186031903,
        0.0482516061458583, 0.101439036467562, 0.811302368396859) * wide;
    let x = saturate((log2(max(inset, vec3f(1e-10))) + 12.47393) / (4.026069 + 12.47393));
    let x2 = x * x;
    let x4 = x2 * x2;
    let contrast = 15.5*x4*x2 - 40.14*x4*x + 31.96*x4 - 6.868*x2*x + 0.4298*x2 + 0.1191*x - 0.00232;
    let outset = mat3x3f(
        1.1271005818144368, -0.1413297634984383, -0.14132976349843826,
        -0.11060664309660323, 1.157823702216272, -0.11060664309660294,
        -0.016493938717834573, -0.016493938717834257, 1.2519364065950405) * contrast;
    return saturate(mat3x3f(
        1.6605, -0.1246, -0.0182, -0.5876, 1.1329, -0.1006, -0.0728, -0.0083, 1.1187)
        * pow(max(outset, vec3f(0.0)), vec3f(2.2)));
}

fn neutral(color: vec3f) -> vec3f {
    let low = min(color.r, min(color.g, color.b));
    let c = color - select(0.04, low - 6.25*low*low, low < 0.08);
    let peak = max(c.r, max(c.g, c.b));
    if peak < 0.76 { return c; }
    let new_peak = 1.0 - 0.0576 / (peak - 0.52);
    let gray = 1.0 - 1.0 / (0.15*(peak - new_peak) + 1.0);
    return mix(c * (new_peak / peak), vec3f(new_peak), gray);
}

fn display_color(linear: vec3f) -> vec3f {
    let c = tone_map(linear);
    if frame.encode_srgb == 0u { return c; }
    return select(1.055 * pow(c, vec3f(0.41666)) - 0.055, 12.92 * c, c <= vec3f(0.0031308));
}
