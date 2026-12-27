use wgpu::naga::{
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

fn validate(source: &str) {
    validate_with(source, Capabilities::empty());
}

fn validate_with(source: &str, caps: Capabilities) {
    let module = wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    let info = Validator::new(ValidationFlags::all(), caps)
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    for (index, entry) in module.entry_points.iter().enumerate() {
        let usage = info.get_entry_point(index);
        let count = module
            .global_variables
            .iter()
            .filter(|(handle, var)| {
                matches!(var.space, wgpu::naga::AddressSpace::Storage { .. })
                    && !usage[*handle].is_empty()
            })
            .count();
        let mut textures = 0;
        let mut samplers = 0;
        for (handle, var) in module.global_variables.iter() {
            if usage[handle].is_empty() {
                continue;
            }
            match module.types[var.ty].inner {
                wgpu::naga::TypeInner::Image { .. } => textures += 1,
                wgpu::naga::TypeInner::Sampler { .. } => samplers += 1,
                _ => {}
            }
        }
        assert!(
            textures <= 16 && samplers <= 16,
            "{} uses {textures} textures, {samplers} samplers",
            entry.name
        );
        assert!(count <= 8, "{} uses {count} storage buffers", entry.name);
    }
}

#[test]
fn cull() {
    validate(concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/cull.wgsl")
    ));
}

#[test]
fn draw() {
    validate(concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/cluster.wgsl"),
        include_str!("../src/shaders/draw.wgsl")
    ));
}

#[test]
fn fullscreen() {
    validate(concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/fullscreen.wgsl")
    ));
}

#[test]
fn shadow_depth() {
    validate(concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/cluster.wgsl"),
        include_str!("../src/shaders/cast.wgsl")
    ));
}

#[test]
fn shadow_receivers() {
    let source = concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/cluster.wgsl"),
        include_str!("../src/shaders/draw.wgsl")
    )
    .replace("// @shadow ", "")
        + include_str!("../src/shaders/receive.wgsl");
    validate_with(&source, Capabilities::CUBE_ARRAY_TEXTURES);
}

#[test]
fn environments() {
    validate(include_str!("../src/shaders/filter.wgsl"));
    validate(concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/backdrop.wgsl")
    ));
    let source = concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/common.wgsl"),
        include_str!("../src/shaders/cluster.wgsl"),
        include_str!("../src/shaders/draw.wgsl")
    )
    .replace("// @environment ", "")
        + include_str!("../src/shaders/environment.wgsl");
    validate(&source);
    validate_with(
        &(source.replace("// @shadow ", "") + include_str!("../src/shaders/receive.wgsl")),
        Capabilities::CUBE_ARRAY_TEXTURES,
    );
}

#[test]
fn skin() {
    let common = concat!(
        include_str!("../src/shaders/frame.wgsl"),
        include_str!("../src/shaders/common.wgsl")
    );
    validate(&[common, include_str!("../src/shaders/pose.wgsl")].concat());
    validate(
        &[common, include_str!("../src/shaders/cull.wgsl")]
            .concat()
            .replace("// @skin ", ""),
    );
    let vertices = [
        common,
        include_str!("../src/shaders/cluster.wgsl"),
        include_str!("../src/shaders/skin.wgsl"),
    ]
    .concat();
    validate(
        &[
            &vertices,
            include_str!("../src/shaders/cast.wgsl"),
            include_str!("../src/shaders/skin_cast.wgsl"),
        ]
        .concat(),
    );
    let source = [
        &vertices,
        include_str!("../src/shaders/draw.wgsl"),
        include_str!("../src/shaders/skin_draw.wgsl"),
        include_str!("../src/shaders/receive.wgsl"),
        include_str!("../src/shaders/environment.wgsl"),
    ]
    .concat()
    .replace("// @shadow ", "")
    .replace("// @environment ", "");
    validate_with(&source, Capabilities::CUBE_ARRAY_TEXTURES);
}

#[path = "../src/shaders.rs"]
mod shaders;

#[test]
fn morph() {
    validate(&shaders::pose(true));
    for skin in [false, true] {
        validate(&shaders::cull(skin, true));
        validate(&shaders::cast(skin, true));
        validate_with(
            &shaders::draw(true, true, skin, true),
            Capabilities::CUBE_ARRAY_TEXTURES,
        );
    }
}
