// Storage layout of Vertex and VertexExt. vec2f alignment keeps strides at 32 and 40.
struct ClusterVertex {
    xy: vec2f,
    znx: vec2f,
    nyz: vec2f,
    uv: vec2f,
}
struct ClusterExt {
    t0: vec2f,
    t1: vec2f,
    c0: vec2f,
    c1: vec2f,
    uv1: vec2f,
}

@group(2) @binding(0) var<storage, read> items: array<ClusterItem>;
@group(2) @binding(1) var<storage, read> vertices: array<ClusterVertex>;
@group(2) @binding(2) var<storage, read> extensions: array<ClusterExt>;

struct Corner {
    node: u32,
    index: u32,
    position: vec3f,
    normal: vec3f,
    uv: vec2f,
}

fn corner(id: u32) -> Corner {
    let item = items[id >> 8u];
    let i = item.vertex + (id & 255u);
    let v = vertices[i];
    return Corner(item.node, i, vec3f(v.xy, v.znx.x), vec3f(v.znx.y, v.nyz), v.uv);
}
