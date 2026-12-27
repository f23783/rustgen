struct Joint {
    inverse: World,
    slot: u32,
}

struct JointSphere {
    sphere: vec4f,
    joint: u32,
}

@group(0) @binding(3) var<storage, read> joints: array<Joint>;
@group(0) @binding(4) var<storage, read_write> palette: array<World>;
@group(0) @binding(5) var<storage, read> ranges: array<vec2u>;
@group(0) @binding(6) var<storage, read> jobs: array<vec4u>;
@group(0) @binding(7) var<storage, read> spheres: array<JointSphere>;
@group(0) @binding(8) var<storage, read_write> geometry: array<vec4f>;

fn compose(row: vec4f, b: World) -> vec4f {
    return row.x*b.x + row.y*b.y + row.z*b.z + vec4f(0,0,0,row.w);
}

@compute @workgroup_size(64)
fn pose(@builtin(global_invocation_id) id: vec3u, @builtin(num_workgroups) groups: vec3u) {
    let i = id.x + id.y * groups.x * 64u;
    if i >= arrayLength(&joints) { return; }
    let j = joints[i];
    let b = j.inverse;
    if j.slot == 0xffffffffu {
        palette[i] = b;
    } else {
        let a = worlds[j.slot];
        palette[i] = World(compose(a.x,b), compose(a.y,b), compose(a.z,b));
    }
}

@compute @workgroup_size(64)
fn bounds(@builtin(global_invocation_id) id: vec3u, @builtin(num_workgroups) groups: vec3u) {
    let i = id.x + id.y * groups.x * 64u;
    if i >= arrayLength(&jobs) { return; }
    let job = jobs[i];
    let range = ranges[job.x];
    var lo = vec3f(3.402823e38);
    var hi = -lo;
    for (var j = job.y; j < job.z; j++) {
        let s = spheres[j];
        var p = s.sphere.xyz;
        var r = vec3f(s.sphere.w);
        if s.joint < range.y {
            let w = palette[range.x + s.joint];
            p = transform(w,p);
            // Row lengths: the exact extent of the moved sphere along each axis.
            r *= vec3f(length(w.x.xyz), length(w.y.xyz), length(w.z.xyz));
        }
        lo = min(lo,p-r);
        hi = max(hi,p+r);
    }
    geometry[job.w] = vec4f((lo+hi)*0.5, length(hi-lo)*0.5);
}
