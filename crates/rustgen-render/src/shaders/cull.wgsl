struct DrawIndexed {
    index_count: u32,
    instance_count: atomic<u32>,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

@group(0) @binding(3) var<storage, read> geometries: array<vec4f>;
@group(0) @binding(4) var<storage, read> node_batch: array<u32>;
@group(0) @binding(5) var<storage, read> batch_base: array<u32>;
@group(0) @binding(6) var<storage, read_write> indirect: array<DrawIndexed>;
@group(0) @binding(7) var<storage, read_write> visible: array<u32>;

@compute @workgroup_size(64)
fn cull(@builtin(global_invocation_id) id: vec3u, @builtin(num_workgroups) groups: vec3u) {
    compact(id, groups, 0u, 0u);
}

@compute @workgroup_size(64)
fn cull_shadow(@builtin(global_invocation_id) id: vec3u, @builtin(num_workgroups) groups: vec3u) {
    // A shadow camera has no lights or output encoding. Reuse these uniform
    // words for element offsets, keeping storage bindings aligned at zero.
    compact(id, groups, frame.light_count, frame.encode_srgb);
}

fn compact(id: vec3u, groups: vec3u, draw_base: u32, visible_base: u32) {
    let slot = id.x + id.y * groups.x * 64u;
    if slot >= frame.nodes { return; }
    let g = node_batch[slot];
    if g == 0xffffffffu { return; }

    if !in_view(slot) { return; }
    let j = atomicAdd(&indirect[draw_base + g].instance_count, 1u);
    visible[visible_base + batch_base[g] + j] = slot;
}

fn in_view(slot: u32) -> bool {
    // @skin let posed = meshes[slot].visible;
    // @skin if posed > 1u { return intersects(geometries[posed - 2u]); }
    let sphere = geometries[meshes[slot].geometry];
    let w = worlds[slot];
    let center = transform(w, sphere.xyz);
    let scale2 = w.x.xyz*w.x.xyz + w.y.xyz*w.y.xyz + w.z.xyz*w.z.xyz;
    let radius = sphere.w * sqrt(max(scale2.x, max(scale2.y, scale2.z)));
    return intersects(vec4f(center,radius));
}

fn intersects(sphere: vec4f) -> bool {
    let center = sphere.xyz;
    let radius = sphere.w;
    for (var i = 0u; i < 6u; i++) {
        let plane = frame.planes[i];
        if dot(plane.xyz, center) + plane.w < -radius { return false; }
    }
    return true;
}

@group(0) @binding(8) var<storage, read> items: array<ClusterItem>;
@group(0) @binding(9) var<storage, read> triangles: array<u32>;
// Visible nodes, for statistics only.
@group(0) @binding(10) var<storage, read_write> seen: atomic<u32>;
@group(0) @binding(11) var<storage, read_write> indices: array<u32>;

var<workgroup> hidden: bool;

// Every cluster owns fixed index slots, so triangles keep one order in every frame.
// A culled cluster repeats one corner: the triangles cover no pixels.
@compute @workgroup_size(128)
fn cull_clusters(@builtin(workgroup_id) group: vec3u, @builtin(num_workgroups) groups: vec3u,
                 @builtin(local_invocation_index) lane: u32) {
    let id = group.x + group.y * groups.x;
    if id >= arrayLength(&items) { return; }
    let item = items[id];
    if lane == 0u {
        hidden = !in_view(item.node);
        // Each node occupies one contiguous run of items.
        if !hidden && (id == 0u || items[id - 1u].node != item.node) { atomicAdd(&seen, 1u); }
    }
    workgroupBarrier();
    if lane >= item.count { return; }
    let tri = select(triangles[item.triangle + lane], 0u, hidden);
    let dst = item.index + 3u * lane;
    let high = id << 8u;
    indices[dst] = high | (tri & 255u);
    indices[dst + 1u] = high | ((tri >> 8u) & 255u);
    indices[dst + 2u] = high | (tri >> 16u);
}
