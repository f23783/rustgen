@group(3) @binding(0) var<storage, read> targets: array<u32>;
@group(3) @binding(1) var<storage, read> state: array<u32>;

struct Attributes {
    p: vec3f,
    n: vec3f,
    color: vec4f,
}

fn delta(i: u32) -> vec3f {
    return bitcast<vec3f>(vec3u(targets[i], targets[i+1u], targets[i+2u]));
}

fn morph(slot: u32, vertex_id: u32, base: Attributes) -> Attributes {
    let record = state[slot];
    let words = state[record+2u];
    let rows = state[record] + 2u * vertex_id * words;
    let deltas = state[record+1u];
    let stride = state[record+3u];
    let masks = record + 5u;
    var v = base;
    for (var word = 0u; word < words; word++) {
        let row = rows + word * 2u;
        let mask_bits = targets[row];
        let first = targets[row+1u];
        var both = mask_bits & state[masks+word];
        while both != 0u {
            let bit = firstTrailingBit(both);
            both &= both-1u;
            let rank = countOneBits(mask_bits & ((1u << bit) - 1u));
            let i = deltas + (first + rank) * stride;
            let w = bitcast<f32>(state[masks + words + word*32u + bit]);
            v.p += delta(i) * w;
            if stride >= 6u { v.n += delta(i+3u) * w; }
            if stride == 10u {
                v.color += vec4f(delta(i+6u), bitcast<f32>(targets[i+9u])) * w;
            }
        }
    }
    return v;
}
