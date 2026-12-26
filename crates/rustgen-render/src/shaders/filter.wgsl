// CubeCamera (WebGPU), CubeMapGenerator, PMREMUtils, BackgroundBlurGenerator
// and WebGPUTexturePassUtils, three.js r188 (three-LICENSE).
struct Face {
    @builtin(position) clip: vec4f,
    @location(0) ray: vec3f,
}

@vertex
fn vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) face: u32) -> Face {
    let p = array(vec2f(-1,-1), vec2f(-1,3), vec2f(3,-1))[i];
    // Native cube direction. CubeCamera looks down -X for layer zero.
    let directions = array(vec3f(1,p.y,-p.x), vec3f(-1,p.y,p.x),
                           vec3f(p.x,1,-p.y), vec3f(p.x,-1,p.y),
                           vec3f(p.x,p.y,1), vec3f(-p.x,p.y,-1));
    return Face(vec4f(p,0,1), directions[face]);
}

@group(0) @binding(0) var linear_s: sampler;
@group(0) @binding(1) var panorama: texture_2d<f32>;
@group(0) @binding(2) var source: texture_cube<f32>;
@group(0) @binding(3) var<uniform> params: vec4f;

fn flip(d: vec3f) -> vec3f { return vec3f(-d.x,d.yz); }

fn latlong(d: vec3f) -> vec3f {
    // HDRLoader flipY, with the original top-to-bottom upload.
    // An odd face size can place a sharp backdrop texel exactly on a pole.
    var u = 0.5;
    if any(d.xz != vec2f(0)) { u += atan2(d.z,d.x) * 0.15915494309189535; }
    let v = asin(clamp(d.y,-1.0,1.0)) * 0.3183098861837907 + 0.5;
    return textureSampleLevel(panorama, linear_s, vec2f(u,1.0-v), 0).rgb;
}

@fragment
fn sharp(f: Face) -> @location(0) vec4f {
    return vec4f(latlong(normalize(flip(f.ray))), 1);
}

@fragment
fn project(f: Face) -> @location(0) vec4f {
    let n = normalize(flip(f.ray));
    let dx = dpdx(n)*0.25;
    let dy = -dpdy(n)*0.25;
    let c = latlong(normalize(n-dx-dy)) + latlong(normalize(n+dx-dy))
          + latlong(normalize(n-dx+dy)) + latlong(normalize(n+dx+dy));
    return vec4f(c*0.25, 1);
}

@fragment
fn downsample(f: Face) -> @location(0) vec4f {
    return textureSampleLevel(source, linear_s, f.ray, 0);
}

fn read_cube(d: vec3f, lod: f32) -> vec3f {
    return textureSampleLevel(source, linear_s, flip(d), lod).rgb;
}

fn tangent_of(n: vec3f) -> vec3f {
    let up = select(vec3f(1,0,0),vec3f(0,0,1),abs(n.z)<0.999);
    return normalize(cross(up,n));
}

@fragment
fn ggx(f: Face) -> @location(0) vec4f {
    let n = normalize(flip(f.ray));
    let roughness = params.x;
    if roughness < 0.001 { return vec4f(read_cube(n,0),1); }
    let alpha = roughness * roughness;
    let a2 = alpha * alpha;
    let t = tangent_of(n);
    let b = cross(n,t);
    var sum = vec4f(0);
    for (var i=0u; i<256u; i++) {
        let x = f32(i)/256.0;
        let y = f32(reverseBits(i))*2.3283064365386963e-10;
        let inv_q = 1.0/(1.0-x+a2*x);
        let nl = (1.0-x-a2*x)*inv_q;
        if nl > 0.0 {
            let phi = y*6.283185307179586;
            let sin_theta = alpha*2.0*sqrt(x*(1.0-x))*inv_q;
            let l = n*nl+(t*cos(phi)+b*sin(phi))*sin_theta;
            let lod = max(log2(a2*inv_q)+params.y,0.0);
            sum += vec4f(read_cube(l,lod),1)*nl;
        }
    }
    return vec4f(sum.rgb/sum.w,1);
}

fn axis_ray(axis: i32, uv: vec2f) -> vec3f {
    return select(select(vec3f(uv,1),vec3f(uv.x,1,uv.y),axis==1),vec3f(1,uv),axis==0);
}

@fragment
fn integrate(f: Face) -> @location(0) vec4f {
    let n = normalize(flip(f.ray));
    let alpha = params.x * params.x;
    let a2 = alpha * alpha;
    let size = i32(params.z);
    var sum = vec4f(0);
    for (var axis=0; axis<3; axis++) {
        for (var y=0; y<size; y++) {
            for (var x=0; x<size; x++) {
                let uv = (vec2f(f32(x),f32(y))+0.5)*(2.0/params.z)-1.0;
                let ray = axis_ray(axis,uv);
                let r = inverseSqrt(dot(uv,uv)+1.0);
                let cosine = dot(n,ray);
                let nl = abs(cosine)*r;
                let d = a2+1.0+(a2-1.0)*nl;
                let weight = nl*r*r*r/(d*d);
                sum += vec4f(read_cube(select(ray,-ray,cosine<0.0),params.y),1)*weight;
            }
        }
    }
    return vec4f(sum.rgb/sum.w,1);
}

fn local_tap(d: vec3f) -> vec4f {
    let a = abs(d);
    let m = max(max(a.x,a.y),a.z);
    return vec4f(read_cube(d,select(params.y,params.y-2.0*log2(m),m<1.0)),1);
}

@fragment
fn gaussian(f: Face) -> @location(0) vec4f {
    let n = normalize(flip(f.ray));
    let falloff = params.x;
    let size = i32(params.z);
    let radius = i32(params.w);
    let spacing = 2.0/params.z;
    var sum = vec4f(0);
    if radius > 0 {
        let t = tangent_of(n);
        let b = cross(n,t);
        for (var i = -radius; i<=radius; i++) {
            let limit = i32(sqrt(f32(radius*radius-i*i)+0.5));
            let ox = f32(i)*spacing;
            let row = n+t*ox;
            for (var j=0; j<=limit; j++) {
                let oy = f32(j)*spacing;
                let r2 = ox*ox + oy*oy;
                let theta = atan(sqrt(r2));
                let r = inverseSqrt(r2+1.0);
                let weight = exp(falloff*(theta*theta))*(r*r*r);
                let dy = b*oy;
                sum += local_tap(row+dy)*weight;
                if j>0 { sum += local_tap(row-dy)*weight; }
            }
        }
    } else {
        for (var axis=0; axis<3; axis++) {
            for (var y=0; y<size; y++) {
                for (var x=0; x<size; x++) {
                    let d = axis_ray(axis,(vec2f(f32(x),f32(y))+0.5)*spacing-1.0);
                    let r2 = dot(d,d);
                    let area = inverseSqrt(r2*r2*r2);
                    let theta = acos(clamp(dot(n,d*inverseSqrt(r2)),-1.0,1.0));
                    let opposite = 3.141592653589793-theta;
                    sum += vec4f(read_cube(d,params.y),1)*(exp(falloff*(theta*theta))*area);
                    sum += vec4f(read_cube(-d,params.y),1)*(exp(falloff*(opposite*opposite))*area);
                }
            }
        }
    }
    return vec4f(sum.rgb/sum.w,1);
}
