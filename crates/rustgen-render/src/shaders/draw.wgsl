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

@group(0) @binding(3) var<storage, read> materials: array<vec4f>;
@group(0) @binding(4) var<storage, read> lights: array<Light>;
@group(0) @binding(5) var dfg_lut: texture_2d<f32>;
@group(0) @binding(6) var dfg_sampler: sampler;

override colors: bool = false;
override flat_shading: bool = false;
override mask: bool = false;
override blend: bool = false;
override has_color: bool = false;
override has_mr: bool = false;
override has_normal: bool = false;
override has_ao: bool = false;
override has_emission: bool = false;

@group(1) @binding(0) var color_map: texture_2d_array<f32>;
@group(1) @binding(1) var color_s: sampler;
@group(1) @binding(2) var mr_map: texture_2d_array<f32>;
@group(1) @binding(3) var mr_s: sampler;
@group(1) @binding(4) var normal_map: texture_2d_array<f32>;
@group(1) @binding(5) var normal_s: sampler;
@group(1) @binding(6) var ao_map: texture_2d_array<f32>;
@group(1) @binding(7) var ao_s: sampler;
@group(1) @binding(8) var emission_map: texture_2d_array<f32>;
@group(1) @binding(9) var emission_s: sampler;

struct Plain {
    @builtin(position) clip: vec4f,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) @interpolate(flat) material: u32,
    // @shadow @location(8) world: vec3f,
}

struct Varyings {
    @builtin(position) clip: vec4f,
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) @interpolate(flat) material: u32,
    @location(3) uv: vec2f,
    @location(4) tangent: vec4f,
    @location(5) color: vec4f,
    @location(6) uv1: vec2f,
    @location(7) bitangent: vec3f,
    // @shadow @location(8) world: vec3f,
}

fn project(p: vec3f, n: vec3f, slot: u32) -> Plain {
    let w = worlds[slot];
    // Cofactor rows, scaled by |det| relative to the inverse transpose.
    let x = cross(w.y.xyz, w.z.xyz);
    let y = cross(w.z.xyz, w.x.xyz);
    let z = cross(w.x.xyz, w.y.xyz);
    let normal = vec3f(dot(x, n), dot(y, n), dot(z, n)) * sign(dot(x, w.x.xyz));
    return projected(p, normal, slot, w);
}

fn projected(p: vec3f, normal: vec3f, slot: u32, w: World) -> Plain {
    // Match the multiplication order in three.js mediumpModelViewMatrix.
    let model = transpose(mat4x4f(w.x, w.y, w.z, vec4f(0.0, 0.0, 0.0, 1.0)));
    let model_view = frame.view * model;
    let position = model_view * vec4f(p, 1.0);
    var id = meshes[slot].material;
    // @shadow id |= (meshes[slot].flags & 2u) << 30u;
    return Plain(frame.projection * position, position.xyz,
                 normalize((frame.view * vec4f(normal, 0.0)).xyz), id,
                 // @shadow transform(w, p),
    );
}

fn expand(v: Plain) -> Varyings {
    return Varyings(v.clip, v.position, v.normal, v.material,
                    vec2f(0), vec4f(0), vec4f(1), vec2f(0), vec3f(0),
                    // @shadow v.world,
    );
}

@vertex
fn vertex(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) slot: u32) -> Plain {
    return project(p, n, slot);
}

@vertex
fn vertex_uv(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) slot: u32,
             @location(3) uv: vec2f) -> Varyings {
    return project_uv(p, n, slot, uv);
}

fn project_uv(p: vec3f, n: vec3f, slot: u32, uv: vec2f) -> Varyings {
    var v = expand(project(p, n, slot));
    v.uv = uv;
    return v;
}

@vertex
fn instanced_ext(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) slot: u32,
              @location(3) uv: vec2f, @location(4) tangent: vec4f,
              @location(5) color: vec4f, @location(6) uv1: vec2f) -> Varyings {
    return vertex_ext(p, n, slot, uv, tangent, color, uv1);
}

fn direction(w: World, n: vec3f) -> vec3f {
    return vec3f(dot(w.x.xyz, n), dot(w.y.xyz, n), dot(w.z.xyz, n));
}

fn vertex_ext(p: vec3f, n: vec3f, slot: u32, uv: vec2f, tangent: vec4f,
              color: vec4f, uv1: vec2f) -> Varyings {
    let w = worlds[slot];
    let t = direction(w, tangent.xyz);
    let v = project(p, n, slot);
    // three.js Bitangent.js (r188) builds this per vertex and interpolates it.
    let view_t = (frame.view * vec4f(t, 0)).xyz;
    return extended(v, uv, vec4f(view_t, tangent.w), color, uv1);
}

fn extended(v: Plain, uv: vec2f, tangent: vec4f, color: vec4f, uv1: vec2f) -> Varyings {
    let view_t = tangent.xyz;
    let bitangent = cross(v.normal, view_t * inverseSqrt(max(dot(view_t, view_t), 1e-30))) * tangent.w;
    return Varyings(v.clip, v.position, v.normal, v.material, uv,
                    vec4f(view_t, tangent.w), color, uv1, bitangent,
                    // @shadow v.world,
    );
}

struct Surface {
    m: Material,
    alpha: f32,
    ao: f32,
    normal: vec3f,
}

fn material_id(packed: u32) -> u32 {
    var id = packed;
    // @shadow id &= 0x7fffffffu;
    return id;
}

fn params(id: u32) -> u32 {
    return 2u * (frame.material_count + id);
}

fn surface(input: Varyings) -> Surface {
    let id = material_id(input.material);
    let c = materials[2u*id];
    let e = materials[2u*id+1u];
    var s = Surface(Material(c.rgb, c.w, e.rgb, e.w), 1, 1, vec3f(0, 0, 1));
    if colors {
        s.m.color *= input.color.rgb;
        s.alpha *= input.color.a;
    }
    if blend { s.alpha *= materials[params(id)].w; }
    return s;
}

fn sample_map(tex: texture_2d_array<f32>, smp: sampler, input: Varyings, index: u32) -> vec4f {
    let i = 4u * frame.material_count + 10u * material_id(input.material) + 2u * index;
    let u = materials[i];
    let v = materials[i+1u];
    let uv = vec3f(select(input.uv, input.uv1, v.w == 1.0), 1);
    return textureSample(tex, smp, vec2f(dot(u.xyz, uv), dot(v.xyz, uv)), i32(u.w));
}

fn mapped(input: Varyings) -> Surface {
    var s = surface(input);
    if has_color {
        let c = sample_map(color_map, color_s, input, 0u);
        s.m.color *= c.rgb;
        s.alpha *= c.a;
    }
    if has_mr {
        let mr = sample_map(mr_map, mr_s, input, 1u);
        s.m.roughness *= mr.g;
        s.m.metalness *= mr.b;
    }
    if has_normal {
        let n = sample_map(normal_map, normal_s, input, 2u).xyz * 2.0 - 1.0;
        s.normal = vec3f(n.xy * materials[params(material_id(input.material))].xy, n.z);
    }
    if has_ao {
        let ao = sample_map(ao_map, ao_s, input, 3u).r;
        s.ao = (ao-1.0)*materials[params(material_id(input.material))].z + 1.0;
    }
    if has_emission { s.m.emissive *= sample_map(emission_map, emission_s, input, 4u).rgb; }
    return s;
}

fn output_color(linear: vec3f, alpha: f32, id: u32) -> vec4f {
    if mask {
        let cutoff = materials[params(id)+1u].x;
        if cutoff > 0.0 && alpha <= cutoff { discard; }
    }
    let a = select(1.0, alpha, blend);
    return encode_color(linear, a);
}

@fragment
fn basic(input: Plain) -> @location(0) vec4f {
    let s = surface(expand(input));
    return output_color(s.m.color + s.m.emissive, s.alpha, material_id(input.material));
}

@fragment
fn basic_colored(input: Varyings) -> @location(0) vec4f {
    let s = surface(input);
    return output_color(s.m.color + s.m.emissive, s.alpha, material_id(input.material));
}

@fragment
fn basic_mapped(input: Varyings) -> @location(0) vec4f {
    let s = mapped(input);
    return output_color(s.m.color*s.ao + s.m.emissive, s.alpha, material_id(input.material));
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

// TangentUtils uses the geometry UV and TSL dFdy is -dpdy in WGSL.
fn perturb(input: Varyings, n: vec3f, normal: vec3f, face: f32) -> vec3f {
    let q0 = dpdx(input.position);
    let q1 = -dpdy(input.position);
    let st0 = dpdx(input.uv);
    let st1 = -dpdy(input.uv);
    let p1 = cross(q1, n);
    let p0 = cross(n, q0);
    var t = p1 * st0.x + p0 * st1.x;
    var b = p1 * st0.y + p0 * st1.y;
    let det = max(dot(t, t), dot(b, b));
    let scale = select(inverseSqrt(det), 0.0, det == 0.0);
    t *= scale;
    b *= scale;
    if any(input.tangent.xyz != vec3f(0)) {
        t = normalize(input.tangent.xyz);
        b = normalize(input.bitangent);
    }
    return normalize((t*normal.x + b*normal.y)*face + n*normal.z);
}

fn multi_bounce(visibility: f32, albedo: vec3f) -> vec3f {
    let a = albedo*2.0404 - 0.3324;
    let b = albedo*(-4.7951) + 0.6417;
    let c = albedo*2.7552 + 0.6903;
    return max(((visibility*a+b)*visibility+c)*visibility, vec3f(visibility));
}

fn light_surface(input: Varyings, front: bool, s: Surface) -> vec4f {
    let m = s.m;
    var geometry_normal = normalize(input.normal);
    if flat_shading {
        geometry_normal = normalize(cross(dpdx(input.position), -dpdy(input.position)));
    }
    let delta = max(abs(dpdx(geometry_normal)), abs(dpdy(geometry_normal)));
    let roughness = min(1.0, max(m.roughness, 0.045) + max(delta.x, max(delta.y, delta.z)));
    let alpha = roughness * roughness;
    let a2 = alpha * alpha;
    let face = select(-1.0, 1.0, front);
    var n = select(geometry_normal*face, geometry_normal, flat_shading);
    if has_normal { n = perturb(input, n, s.normal, face); }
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
        // @shadow if (input.material & 0x80000000u) != 0u {
        // @shadow     color *= shadow_factor(i, light, input.world, n, input.clip.xy);
        // @shadow }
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
    var irradiance = ambient;
    var radiance = ambient / 3.141592653589793;
    // @environment let reflected = normalize(mix(reflect(-v,n),n,a2));
    // @environment radiance += environment_light(reflected,roughness)*environment.intensity;
    // @environment irradiance += environment_light(n,1.0)*3.141592653589793*environment.intensity;
    var indirect_diffuse = irradiance * diffuse * (1.0 - dielectric_total);
    var indirect_specular = radiance * total;
    if has_ao {
        let so = saturate(s.ao + pow(nv+s.ao, exp2(-16.0*roughness-1.0)) - 1.0);
        indirect_diffuse *= multi_bounce(s.ao, m.color*(1.0-m.metalness));
        indirect_specular *= multi_bounce(so, f0);
    }
    let color = (direct_diffuse + indirect_diffuse) + (direct_specular + indirect_specular);
    return output_color(color + m.emissive, s.alpha, material_id(input.material));
}

@fragment
fn standard(input: Plain, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let v = expand(input);
    return light_surface(v, front, surface(v));
}

@fragment
fn standard_colored(input: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return light_surface(input, front, surface(input));
}

@fragment
fn standard_mapped(input: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return light_surface(input, front, mapped(input));
}

@vertex
fn clustered(@builtin(vertex_index) id: u32) -> Plain {
    let v = corner(id);
    return project(v.position, v.normal, v.node);
}

@vertex
fn clustered_uv(@builtin(vertex_index) id: u32) -> Varyings {
    let v = corner(id);
    return project_uv(v.position, v.normal, v.node, v.uv);
}

@vertex
fn clustered_ext(@builtin(vertex_index) id: u32) -> Varyings {
    let v = corner(id);
    let e = extensions[v.index];
    return vertex_ext(v.position, v.normal, v.node, v.uv,
                      vec4f(e.t0, e.t1), vec4f(e.c0, e.c1), e.uv1);
}
