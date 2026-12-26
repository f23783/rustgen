// Background, SceneProperties and cubeTextureBicubic, three.js r188 (three-LICENSE).
struct Sky {
    rotation: mat4x4f,
    intensity: f32,
    blur: f32,
}
@group(0) @binding(3) var<uniform> sky: Sky;
@group(0) @binding(4) var sky_map: texture_cube<f32>;
@group(0) @binding(5) var sky_s: sampler;

struct Sphere {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
}

@vertex
fn vertex(@location(0) p:vec3f, @location(1) normal:vec3f) -> Sphere {
    let view = frame.view*vec4f(p,0);
    let clip = frame.projection*vec4f(view.xyz,1);
    return Sphere(clip.xyww,normal);
}

fn sample_sky(d:vec3f) -> vec3f {
    return textureSampleLevel(sky_map,sky_s,vec3f(-d.x,d.yz),0).rgb;
}

fn tap(axis:i32,side:f32,uv:vec2f) -> vec3f {
    let ray = vec3f(uv*2.0-1.0,side);
    return sample_sky(select(select(ray,ray.yzx,axis==1),ray.zxy,axis==0));
}

fn bicubic(direction:vec3f) -> vec3f {
    let a = abs(direction);
    let axis = select(select(1,2,a.z>a.y),0,a.x>a.z && a.x>a.y);
    let d = direction/max(max(a.x,a.y),a.z);
    let side = d[axis];
    let uv = select(select(d.xy,d.zx,axis==1),d.yz,axis==0)*0.5+0.5;
    let size = f32(textureDimensions(sky_map,0).x);
    let p = uv*size-0.5;
    let i = floor(p);
    let f = p-i;
    let s = (f*(f*(f*(-2.0)+3.0)+3.0)+1.0)/6.0;
    let q = 1.0-f;
    let t0 = (i+0.5-q*q*q/((1.0-s)*6.0))/size;
    let t1 = (i+1.5+f*f*f/(s*6.0))/size;
    return mix(mix(tap(axis,side,t0),tap(axis,side,vec2f(t1.x,t0.y)),s.x),
               mix(tap(axis,side,vec2f(t0.x,t1.y)),tap(axis,side,t1),s.x),s.y);
}

@fragment
fn fragment(s:Sphere) -> @location(0) vec4f {
    let d = (sky.rotation*vec4f(normalize(s.normal),0)).xyz;
    var color: vec3f;
    if sky.blur > 0.0 { color = bicubic(d); } else { color = sample_sky(d); }
    return encode_color(color*sky.intensity,1);
}
