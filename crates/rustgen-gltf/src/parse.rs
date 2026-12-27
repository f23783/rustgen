use crate::{
    Document, EncodedImage, Error, animation, geometry, invalid, material::ExtraTransforms,
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use gltf::json::{
    self, Value,
    validation::{Checked, Validate},
};

type Resolver<'a> = dyn FnMut(&str) -> Option<Vec<u8>> + 'a;

fn percent(s: &str) -> Result<Vec<u8>, Error> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let mut digit = || {
                bytes
                    .next()
                    .and_then(|x| char::from(x).to_digit(16))
                    .ok_or_else(|| invalid("invalid percent encoding"))
            };
            (digit()? * 16 + digit()?) as u8
        } else {
            b
        });
    }
    Ok(out)
}

fn resource(uri: &str, resolve: &mut Resolver<'_>) -> Result<(Vec<u8>, String), Error> {
    if let Some(data) = uri.strip_prefix("data:") {
        let (header, data) = data.split_once(',').ok_or_else(|| invalid("data URI"))?;
        let mut fields = header.split(';');
        let mime = fields.next().unwrap_or_default().to_owned();
        let bytes = percent(data)?;
        let bytes = if fields.any(|s| s.eq_ignore_ascii_case("base64")) {
            let engine = if bytes.ends_with(b"=") {
                STANDARD
            } else {
                STANDARD_NO_PAD
            };
            engine.decode(bytes).map_err(invalid)?
        } else {
            bytes
        };
        return Ok((bytes, mime));
    }
    let name = String::from_utf8(percent(uri)?).map_err(invalid)?;
    let bytes = resolve(&name).ok_or_else(|| Error::Missing(name.clone()))?;
    let mime = match name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "",
    };
    Ok((bytes, mime.to_owned()))
}

fn supported(name: &str) -> bool {
    matches!(
        name,
        "KHR_lights_punctual"
            | "KHR_materials_unlit"
            | "KHR_materials_emissive_strength"
            | "KHR_texture_transform"
            | "KHR_mesh_quantization"
    )
}

// gltf-json dizinleri u64 üzerinden okuyup u32'ye daraltır. Taşan
// başvuruların var olan bir nesneye dönüşmesini önle.
fn check_indices(value: &Value, field: &str) -> Result<(), Error> {
    match value {
        Value::Object(obj) => {
            for (key, child) in obj {
                if key != "extras" {
                    check_indices(child, if field == "attributes" { field } else { key })?;
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                check_indices(item, field)?;
            }
        }
        Value::Number(n)
            if n.as_u64().is_some_and(|x| x > u32::MAX as u64)
                && matches!(
                    field,
                    "scene"
                        | "nodes"
                        | "children"
                        | "camera"
                        | "mesh"
                        | "skin"
                        | "light"
                        | "bufferView"
                        | "buffer"
                        | "attributes"
                        | "indices"
                        | "material"
                        | "index"
                        | "sampler"
                        | "source"
                        | "joints"
                        | "skeleton"
                        | "inverseBindMatrices"
                        | "input"
                        | "output"
                        | "componentType"
                        | "mode"
                ) =>
        {
            return Err(invalid("index out of range"));
        }
        _ => {}
    }
    Ok(())
}

// Yalnız geçerli köklerden başlanırsa erişilemeyen döngüler gözden kaçar.
// Her düğümün en fazla bir ebeveyni olduğundan her ağaç bir kez gezilir.
fn validate_forest(root: &json::Root) -> Result<(), Error> {
    let mut child = vec![false; root.nodes.len()];
    for node in &root.nodes {
        for i in node.children.iter().flatten() {
            if std::mem::replace(&mut child[i.value()], true) {
                return Err(invalid("more than one parent"));
            }
        }
    }
    let mut stack: Vec<_> = (0..child.len()).filter(|&i| !child[i]).collect();
    let mut visited = 0;
    while let Some(i) = stack.pop() {
        visited += 1;
        stack.extend(root.nodes[i].children.iter().flatten().map(|c| c.value()));
    }
    if visited != root.nodes.len() {
        return Err(invalid("node cycle"));
    }
    Ok(())
}

fn validate(root: &json::Root) -> Result<(), Error> {
    if root.asset.version != "2.0" {
        return Err(invalid("glTF version"));
    }
    // gltf-json 1.4.1 POSITION sınırlarını doğrularken dizine doğrudan erişiyor.
    for p in root.meshes.iter().flat_map(|m| &m.primitives) {
        if p.attributes
            .values()
            .any(|i| i.value() >= root.accessors.len())
        {
            return Err(invalid("accessor index"));
        }
    }
    for camera in &root.cameras {
        let valid = match camera.type_ {
            Checked::Valid(json::camera::Type::Perspective) => camera.perspective.is_some(),
            Checked::Valid(json::camera::Type::Orthographic) => camera.orthographic.is_some(),
            _ => false,
        };
        if !valid {
            return Err(invalid("camera parameters"));
        }
    }
    let mut result = Ok(());
    root.validate(root, json::Path::new, &mut |path, error| {
        use json::validation::Error::*;
        let path = path();
        // Zorunlu eklentiler ayrıca denetlendi. Sınırları gerçek köşelerden
        // hesaplıyoruz. GLTFLoader, verisiz erişimcileri sıfırla başlatır.
        if error == Unsupported
            || (error == Missing
                && (path.as_str().ends_with(".min")
                    || path.as_str().ends_with(".max")
                    || (path.as_str().starts_with("accessors[")
                        && path.as_str().ends_with(".bufferView"))))
        {
            return;
        }
        if result.is_ok() {
            result = Err(invalid(format!("{path}: {error:?}")));
        }
    });
    result?;
    validate_forest(root)
}

pub(super) fn read(bytes: &[u8], resolve: &mut Resolver<'_>) -> Result<Document, Error> {
    let glb = if bytes.starts_with(b"glTF") {
        // Glb::from_slice, uzunluktan 12 çıkarırken taşma denetimi yapmaz.
        if bytes.len() < 12
            || u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize != bytes.len()
        {
            return Err(invalid("GLB length"));
        }
        Some(gltf::binary::Glb::from_slice(bytes).map_err(invalid)?)
    } else {
        None
    };
    let mut raw: Value =
        json::deserialize::from_slice(glb.as_ref().map_or(bytes, |g| &g.json)).map_err(invalid)?;
    let unsupported: Vec<_> = raw["extensionsRequired"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !supported(s))
        .map(str::to_owned)
        .collect();
    if !unsupported.is_empty() {
        return Err(Error::Unsupported(unsupported));
    }
    if !raw.is_object() {
        return Err(invalid("glTF root object"));
    }
    check_indices(&raw, "")?;
    if let Some(scenes) = raw.get_mut("scenes").and_then(Value::as_array_mut) {
        for scene in scenes.iter_mut().filter_map(Value::as_object_mut) {
            scene
                .entry("nodes")
                .or_insert_with(|| Value::Array(Vec::new()));
        }
    }
    let transforms = raw["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .map(ExtraTransforms::read)
        .collect::<Result<_, _>>()?;
    let colored = raw["meshes"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["primitives"].as_array().into_iter().flatten())
        .flat_map(|p| p["targets"].as_array().into_iter().flatten())
        .any(|t| !t["COLOR_0"].is_null());
    // Ayrı okunur: KHR_animation_pointer gibi yeni hedefler bütün dosyayı geçersiz kılmasın.
    let animations = raw
        .as_object_mut()
        .and_then(|o| o.remove("animations"))
        .unwrap_or_default();
    let mut root: json::Root = json::deserialize::from_value(raw).map_err(invalid)?;
    if let Some(lights) = root
        .extensions
        .as_mut()
        .and_then(|e| e.khr_lights_punctual.as_mut())
    {
        for light in &mut lights.lights {
            if let Checked::Valid(json::extensions::scene::khr_lights_punctual::Type::Spot) =
                light.type_
            {
                light.spot.get_or_insert_default();
            }
        }
    }
    validate(&root)?;
    let mut warnings: Vec<_> = root
        .extensions_used
        .iter()
        .filter(|s| !supported(s))
        .map(|s| format!("Desteklenmeyen eklenti: {s}"))
        .collect();
    if colored {
        warnings.push("morph colour target skipped".into());
    }
    let model = gltf::Document::from_json_without_validation(root);
    let mut bin = glb.and_then(|g| g.bin);
    let mut buffers = Vec::new();
    for buffer in model.buffers() {
        let mut data = match buffer.source() {
            gltf::buffer::Source::Bin => bin
                .take()
                .ok_or_else(|| invalid("missing BIN"))?
                .into_owned(),
            gltf::buffer::Source::Uri(uri) => resource(uri, resolve)?.0,
        };
        if data.len() < buffer.length() {
            return Err(invalid("missing buffer data"));
        }
        data.truncate(buffer.length());
        buffers.push(data);
    }
    let views = geometry::views(&model, &buffers)?;
    for a in model.accessors() {
        geometry::validate(&a, &views)?;
    }
    let animations = animation::read(&animations, &model, &views, &mut warnings)?;
    let mut images = Vec::new();
    let mut remaining = crate::IMAGE_LIMIT;
    for image in &model.as_json().images {
        let (bytes, mime) = match (&image.uri, image.buffer_view) {
            (Some(uri), None) => resource(uri, resolve)?,
            (None, Some(i)) if views[i.value()].len() <= remaining => {
                (views[i.value()].to_vec(), String::new())
            }
            _ => return Err(invalid("image source")),
        };
        remaining = remaining
            .checked_sub(bytes.len())
            .ok_or_else(|| invalid("image size"))?;
        let mime = image.mime_type.as_ref().map_or(mime, |m| m.0.clone());
        images.push(EncodedImage { mime, bytes });
    }
    Ok(Document {
        model,
        buffers,
        images,
        transforms,
        animations,
        warnings,
    })
}
