struct Weights {
    @location(7) joints: vec4u,
    @location(8) weights: vec4f,
}

@group(2) @binding(3) var<storage, read> palette: array<World>;
@group(2) @binding(4) var<storage, read> ranges: array<vec2u>;

fn bone(range: vec2u, j: u32) -> World {
    if j >= range.y {
        return World(vec4f(1,0,0,0),vec4f(0,1,0,0),vec4f(0,0,1,0));
    }
    return palette[range.x+j];
}

fn deform(slot: u32, skin: Weights) -> World {
    let range = ranges[(meshes[slot].flags >> 2u) - 1u];
    let a = bone(range,skin.joints.x);
    let b = bone(range,skin.joints.y);
    let c = bone(range,skin.joints.z);
    let d = bone(range,skin.joints.w);
    let w = skin.weights;
    return World(a.x*w.x + b.x*w.y + c.x*w.z + d.x*w.w,
                 a.y*w.x + b.y*w.y + c.y*w.z + d.y*w.w,
                 a.z*w.x + b.z*w.y + c.z*w.z + d.z*w.w);
}
