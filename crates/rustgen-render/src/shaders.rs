type Source = std::borrow::Cow<'static, str>;

pub fn cull(skin: bool, morph: bool) -> Source {
    let source = concat!(
        include_str!("shaders/frame.wgsl"),
        include_str!("shaders/common.wgsl"),
        include_str!("shaders/cull.wgsl")
    );
    let mut source = Source::Borrowed(source);
    if skin {
        source = source.replace("// @skin ", "").into();
    }
    if morph {
        source = (source.replace("sphere.w *", "(sphere.w + reach(slot)) *")
            + include_str!("shaders/reach.wgsl"))
        .into();
    }
    source
}

pub fn pose(morph: bool) -> Source {
    let source = concat!(
        include_str!("shaders/frame.wgsl"),
        include_str!("shaders/common.wgsl"),
        include_str!("shaders/pose.wgsl")
    );
    if morph {
        (source
            .replace("s.sphere.w", "s.sphere.w + reach(job.w)")
            .replace("geometry[job.w]", "geometry[meshes[job.w].visible - 2u]")
            + include_str!("shaders/reach.wgsl"))
        .into()
    } else {
        source.into()
    }
}

pub fn draw(shadows: bool, environment: bool, skin: bool, morph: bool) -> Source {
    let source = concat!(
        include_str!("shaders/frame.wgsl"),
        include_str!("shaders/common.wgsl"),
        include_str!("shaders/cluster.wgsl"),
        include_str!("shaders/draw.wgsl")
    );
    let mut source = Source::Borrowed(source);
    for (enabled, marker, code) in [
        (shadows, "// @shadow ", include_str!("shaders/receive.wgsl")),
        (
            environment,
            "// @environment ",
            include_str!("shaders/environment.wgsl"),
        ),
    ] {
        if enabled {
            source = (source.replace(marker, "") + code).into();
        }
    }
    if skin {
        source.to_mut().push_str(concat!(
            include_str!("shaders/skin.wgsl"),
            include_str!("shaders/skin_draw.wgsl")
        ));
    }
    if morph {
        vertices(&mut source);
    }
    source
}

pub fn cast(skin: bool, morph: bool) -> Source {
    let mut source = Source::Borrowed(concat!(
        include_str!("shaders/frame.wgsl"),
        include_str!("shaders/common.wgsl"),
        include_str!("shaders/cluster.wgsl"),
        include_str!("shaders/cast.wgsl")
    ));
    if skin {
        source.to_mut().push_str(concat!(
            include_str!("shaders/skin.wgsl"),
            include_str!("shaders/skin_cast.wgsl")
        ));
    }
    if morph {
        vertices(&mut source);
    }
    source
}

// Reuse the existing vertex bodies so skinning, tangents and projection stay identical.
fn vertices(source: &mut Source) {
    let mut extra = String::from(include_str!("shaders/morph.wgsl"));
    for entry in source.split("@vertex\nfn ").skip(1) {
        let (signature, body) = entry.split_once('{').unwrap();
        if !signature.contains("@location(2) slot: u32") {
            continue;
        }
        let (body, _) = body.split_once("\n}").unwrap();
        let has_normal = signature.contains("@location(1) n:");
        let has_color = signature.contains("@location(5) color:");
        extra.push_str("@vertex\nfn morph_");
        extra.push_str(
            &signature
                .replacen('(', "(@builtin(vertex_index) vertex_id: u32, ", 1)
                .replace(" p: vec3f", " base_p: vec3f")
                .replace(" n: vec3f", " base_n: vec3f")
                .replace(" color: vec4f", " base_color: vec4f"),
        );
        extra.push('{');
        if has_normal {
            let result = if signature.ends_with("Plain ") {
                "Plain"
            } else {
                "Varyings"
            };
            extra.push_str(&format!(
                "\n    if slot == 0xffffffffu {{ return {result}(); }}"
            ));
        }
        extra.push_str("\n    let attr = morph(slot, vertex_id, Attributes(base_p, ");
        extra.push_str(if has_normal { "base_n, " } else { "vec3f(), " });
        extra.push_str(if has_color {
            "base_color));"
        } else {
            "vec4f()));"
        });
        extra.push_str("\n    let p = attr.p;");
        if has_normal {
            extra.push_str("\n    let n = attr.n;");
        }
        if has_color {
            extra.push_str("\n    let color = attr.color;");
        }
        extra.push_str(body);
        extra.push_str("\n}\n");
    }
    source.to_mut().push_str(&extra);
}
