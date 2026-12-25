use wgpu::naga::{
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

fn validate(source: &str) {
    let module = wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
}

#[test]
fn cull() {
    validate(concat!(
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/cull.wgsl")
    ));
}

#[test]
fn draw() {
    validate(concat!(
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/draw.wgsl")
    ));
}

#[test]
fn fullscreen() {
    validate(include_str!("../src/shaders/fullscreen.wgsl"));
}

#[test]
fn shadow_depth() {
    validate(concat!(
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/cast.wgsl")
    ));
}

#[test]
fn shadow_receivers() {
    let source = concat!(
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/draw.wgsl")
    )
    .replace("// @shadow ", "")
        + include_str!("../src/shaders/receive.wgsl");
    let module =
        wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    // Cube arrays are part of core WebGPU.
    Validator::new(ValidationFlags::all(), Capabilities::CUBE_ARRAY_TEXTURES)
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
}
