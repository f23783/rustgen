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

    let sphere = geometries[meshes[slot].geometry];
    let w = worlds[slot];
    let center = transform(w, sphere.xyz);
    let scale2 = w.x.xyz*w.x.xyz + w.y.xyz*w.y.xyz + w.z.xyz*w.z.xyz;
    let radius = sphere.w * sqrt(max(scale2.x, max(scale2.y, scale2.z)));
    for (var i = 0u; i < 6u; i++) {
        let plane = frame.planes[i];
        if dot(plane.xyz, center) + plane.w < -radius { return; }
    }
    let j = atomicAdd(&indirect[draw_base + g].instance_count, 1u);
    visible[visible_base + batch_base[g] + j] = slot;
}
