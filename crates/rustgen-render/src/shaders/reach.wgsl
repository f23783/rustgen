@group(0) @binding(12) var<storage, read> morph_state: array<u32>;

fn reach(slot: u32) -> f32 {
    let record = morph_state[slot];
    if record == 0u { return 0.0; }
    return bitcast<f32>(morph_state[record+4u]);
}
