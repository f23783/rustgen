// MeshStandardNodeMaterial and PhysicalLightingModel, three.js r188 (three-LICENSE).
struct Material {
    color: vec3f,
    roughness: f32,
    emissive: vec3f,
    metalness: f32,
}

struct Light {
    color: vec3f,
    kind: u32,
    vector: vec3f,
    cutoff: f32,
    decay: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
}

@group(0) @binding(3) var<storage, read> materials: array<Material>;
@group(0) @binding(4) var<storage, read> lights: array<Light>;
@group(0) @binding(5) var dfg_lut: texture_2d<f32>;
@group(0) @binding(6) var dfg_sampler: sampler;

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) @interpolate(flat) material: u32,
}

@vertex
fn vertex(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) slot: u32) -> Varyings {
    let w = worlds[slot];
    // Match the multiplication order in three.js mediumpModelViewMatrix.
    let model = transpose(mat4x4f(w.x, w.y, w.z, vec4f(0.0, 0.0, 0.0, 1.0)));
    let model_view = frame.view * model;
    let position = model_view * vec4f(p, 1.0);
    // Cofactor rows, scaled by |det| relative to the inverse transpose.
    let x = cross(w.y.xyz, w.z.xyz);
    let y = cross(w.z.xyz, w.x.xyz);
    let z = cross(w.x.xyz, w.y.xyz);
    let normal = vec3f(dot(x, n), dot(y, n), dot(z, n)) * sign(dot(x, w.x.xyz));
    return Varyings(frame.projection * position, position.xyz,
                    normalize((frame.view * vec4f(normal, 0.0)).xyz), meshes[slot].material);
}

fn output_color(linear: vec3f) -> vec4f {
    // WebGPURenderer uses a HalfFloatType framebuffer before its sRGB pass.
    let c = max(linear, vec3f(0.0));
    let rgb = vec3f(unpack2x16float(pack2x16float(c.rg)), unpack2x16float(pack2x16float(c.bb)).x);
    if frame.encode_srgb != 0u {
        let high = 1.055 * pow(rgb, vec3f(0.41666)) - 0.055;
        return vec4f(select(high, 12.92 * rgb, rgb <= vec3f(0.0031308)), 1.0);
    }
    return vec4f(rgb, 1.0);
}

@fragment
fn basic(input: Varyings) -> @location(0) vec4f {
    let m = materials[input.material];
    return output_color(m.color + m.emissive);
}

const INV_PI = 0.3183098861837907;

fn scattering(f0: vec3f, dfg: vec2f) -> vec3f {
    let single = f0 * dfg.x + dfg.y;
    let missing = 1.0 - (dfg.x + dfg.y);
    let average = f0 + (1.0 - f0) * 0.047619;
    return single + single * average / (1.0 - missing * average) * missing;
}

fn attenuation(d: f32, cutoff: f32, decay: f32) -> f32 {
    var falloff = 1.0 / max(pow(d, decay), 0.01);
    if cutoff > 0.0 {
        let ratio = d / cutoff;
        let r2 = ratio * ratio;
        let window = saturate(1.0 - r2 * r2);
        falloff *= window * window;
    }
    return falloff;
}

@fragment
fn standard(input: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let m = materials[input.material];
    let geometry_normal = normalize(input.normal);
    let delta = max(abs(dpdx(geometry_normal)), abs(dpdy(geometry_normal)));
    let roughness = min(1.0, max(m.roughness, 0.045) + max(delta.x, max(delta.y, delta.z)));
    let alpha = roughness * roughness;
    let a2 = alpha * alpha;
    let n = select(-geometry_normal, geometry_normal, front);
    let v = normalize(-input.position);
    let nv = saturate(dot(n, v));
    let dielectric = vec3f(0.04);
    let f0 = mix(dielectric, m.color, m.metalness);
    let diffuse = m.color * (1.0 - m.metalness) * INV_PI;
    let dfg = textureSampleLevel(dfg_lut, dfg_sampler, vec2f(roughness, nv), 0.0).rg;
    let compensation = 1.0 + f0 * (1.0 / (dfg.x + dfg.y) - 1.0);
    var ambient = vec3f(0.0);
    var direct_diffuse = vec3f(0.0);
    var direct_specular = vec3f(0.0);
    for (var i = 0u; i < frame.light_count; i++) {
        let light = lights[i];
        if light.kind == 0u {
            ambient += light.color;
            continue;
        }
        var color = light.color;
        var direction = (frame.view * vec4f(light.vector, 0.0)).xyz;
        if light.kind == 2u {
            direction = (frame.view * vec4f(light.vector, 1.0)).xyz - input.position;
            color *= attenuation(length(direction), light.cutoff, light.decay);
        }
        let l = normalize(direction);
        let nl = saturate(dot(n, l));
        if nl <= 0.0 { continue; }
        let h = normalize(l + v);
        let nh = saturate(dot(n, h));
        let vh = saturate(dot(v, h));
        let fresnel = exp2((-5.55473 * vh - 6.98316) * vh);
        let f = f0 * (1.0 - fresnel) + fresnel;
        let gv = nl * sqrt(a2 + (1.0 - a2) * (nv * nv));
        let gl = nv * sqrt(a2 + (1.0 - a2) * (nl * nl));
        let visibility = 0.5 / max(gv + gl, 1e-6);
        let denom = 1.0 - (nh * nh) * (1.0 - a2);
        let distribution = a2 / (denom * denom) * INV_PI;
        let irradiance = nl * color;
        direct_diffuse += irradiance * diffuse * (1.0 - (0.04 * (1.0 - fresnel) + fresnel));
        direct_specular += irradiance * (f * visibility * distribution) * compensation;
    }
    // AmbientLightNode supplies both irradiance and radiance (irradiance / pi).
    let dielectric_total = scattering(dielectric, dfg);
    let total = mix(dielectric_total, scattering(m.color, dfg), m.metalness);
    let total_diffuse = direct_diffuse + ambient * diffuse * (1.0 - dielectric_total);
    let total_specular = direct_specular + ambient / 3.141592653589793 * total;
    return output_color(total_diffuse + total_specular + m.emissive);
}
