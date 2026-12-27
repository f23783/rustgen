use base64::{Engine, engine::general_purpose::STANDARD};
use glam::Vec3;
use rustgen_core::{Alpha, Filter, Light, NONE, Scene, Shading, Side, Transform, Wrap};
use rustgen_gltf::{DecodedImage, Document, Error, Loaded};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn triangle() -> (Value, Vec<u8>) {
    let mut bin = floats(&[0., 0., 0., 1., 0., 0., 0., 1., 0.]);
    bin.extend([0, 1, 2]);
    (
        json!({
            "asset":{"version":"2.0"}, "buffers":[{"byteLength":bin.len()}],
            "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":3}],
            "accessors":[
                {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
                {"bufferView":1,"componentType":5121,"count":3,"type":"SCALAR"}
            ],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
            "nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}]
        }),
        bin,
    )
}

fn glb(model: &Value, bin: &[u8]) -> Vec<u8> {
    let mut bytes = b"glTF\x02\0\0\0\0\0\0\0".to_vec();
    for (kind, mut data, fill) in [
        (b"JSON", model.to_string().into_bytes(), b' '),
        (b"BIN\0", bin.to_vec(), 0),
    ] {
        data.resize(data.len().next_multiple_of(4), fill);
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(kind);
        bytes.extend(data);
    }
    let len = bytes.len() as u32;
    bytes[8..12].copy_from_slice(&len.to_le_bytes());
    bytes
}

fn parse(bytes: &[u8]) -> Result<Document, Error> {
    Document::parse(bytes, &mut |_| None)
}

fn pixel() -> DecodedImage {
    DecodedImage {
        width: 1,
        height: 1,
        rgba: vec![20, 30, 40, 50],
    }
}

fn load(bytes: &[u8], scene: &mut Scene) -> Result<Loaded, Error> {
    let doc = parse(bytes)?;
    doc.instantiate(scene, doc.images().iter().map(|_| pixel()).collect())
}

#[test]
fn glb_equals_json_data_uri() {
    let (mut m, mut data) = triangle();
    data.extend([0, 1, 2, 3]);
    m["buffers"][0]["byteLength"] = json!(data.len());
    m["bufferViews"]
        .as_array_mut()
        .unwrap()
        .push(json!({"buffer":0,"byteOffset":40,"byteLength":3}));
    m["images"] = json!([{"bufferView":2,"mimeType":"image/png"}]);
    let a = parse(&glb(&m, &data)).unwrap();
    m["buffers"][0]["uri"] = json!(format!(
        "data:application/octet-stream;base64,{}",
        STANDARD.encode(data)
    ));
    m["images"] = json!([{"uri":"data:image/png,%01%02%03"}]);
    let b = parse(m.to_string().as_bytes()).unwrap();
    let mut scenes = [Scene::new(), Scene::new()];
    for (doc, scene) in [a, b].iter().zip(&mut scenes) {
        assert_eq!(doc.images()[0].bytes, [1, 2, 3]);
        assert_eq!(doc.images()[0].mime, "image/png");
        let result = doc.instantiate(scene, vec![pixel()]).unwrap();
        assert!(result.warnings.is_empty());
        assert_eq!(scene.len(), 2);
        let g = &scene.geometries()[0];
        assert_eq!(g.indices, [0, 1, 2]);
        assert_eq!(g.vertices[2].position, [0., 1., 0.]);
        assert!(g.ext.is_empty());
        let mat = &scene.materials()[0];
        assert_eq!(mat.metalness, 1.);
        assert!(mat.flat_shading);
    }
    assert_eq!(
        scenes[0].geometries()[0].vertices,
        scenes[1].geometries()[0].vertices
    );
    assert_eq!(scenes[0].materials(), scenes[1].materials());
}

#[test]
fn sparse_stride_normalized_and_quantized() {
    let mut data = Vec::new();
    for i in 0..3u8 {
        data.extend([i, 127, 128, 0, 255, 128, 0, 255]);
    }
    data.extend([1, 0, 0, 0, 0, 255, 128, 64, 2, 0, 0, 0, 0, 0, 255, 255]);
    let m = json!({
        "asset":{"version":"2.0"}, "extensionsRequired":["KHR_mesh_quantization"],
        "buffers":[{"byteLength":data.len()}],
        "bufferViews":[{"buffer":0,"byteLength":24,"byteStride":8},
            {"buffer":0,"byteLength":2,"byteOffset":24},{"buffer":0,"byteLength":4,"byteOffset":28},
            {"buffer":0,"byteLength":4,"byteOffset":32},{"buffer":0,"byteLength":4,"byteOffset":36}],
        "accessors":[
            {"bufferView":0,"componentType":5120,"count":3,"type":"VEC3","normalized":true},
            {"bufferView":0,"byteOffset":4,"componentType":5121,"count":3,"type":"VEC4","normalized":true,
             "sparse":{"count":1,"indices":{"componentType":5123,"bufferView":1},"values":{"bufferView":2}}},
            {"componentType":5123,"count":3,"type":"VEC2","normalized":true,
             "sparse":{"count":1,"indices":{"componentType":5125,"bufferView":3},"values":{"bufferView":4}}}
        ],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"COLOR_0":1,"TEXCOORD_1":2,"TEXCOORD_0":2}}]}],
        "nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}]
    });
    let mut scene = Scene::new();
    load(&glb(&m, &data), &mut scene).unwrap();
    let g = &scene.geometries()[0];
    assert_eq!(g.vertices[2].position, [2. / 127., 1., -1.]);
    assert_eq!(g.ext[0].color, [1., 128. / 255., 0., 1.]);
    assert_eq!(g.ext[1].color, [0., 1., 128. / 255., 64. / 255.]);
    assert_eq!(g.ext[1].uv1, [0., 0.]);
    assert_eq!(g.ext[2].uv1, [0., 1.]);
    assert_eq!(g.vertices[2].uv, [0., 1.]);
    assert!(scene.materials()[0].vertex_colors);
    data[32] = 3;
    assert!(matches!(parse(&glb(&m, &data)), Err(Error::Invalid(_))));
}

#[test]
fn strips_fans_and_shared_meshes() {
    let (mut m, mut data) = triangle();
    data.truncate(36);
    data.extend(floats(&[1., 1., 0.]));
    data.extend([3u32, 1, 0, 2].into_iter().flat_map(u32::to_le_bytes));
    m["buffers"][0]["byteLength"] = json!(data.len());
    m["bufferViews"] =
        json!([{"buffer":0,"byteLength":48},{"buffer":0,"byteOffset":48,"byteLength":16}]);
    m["accessors"][0]["count"] = json!(4);
    m["accessors"][1] = json!({"bufferView":1,"componentType":5125,"count":4,"type":"SCALAR"});
    m["meshes"][0]["primitives"] = json!([
        {"mode":5,"attributes":{"POSITION":0}},
        {"mode":6,"indices":1,"attributes":{"POSITION":0}}
    ]);
    m["nodes"] = json!([{"mesh":0},{"mesh":0},{"mesh":0}]);
    m["scenes"] = json!([{"nodes":[0]},{"nodes":[1,2]}]);
    m["scene"] = json!(1);
    let mut scene = Scene::new();
    let result = load(&glb(&m, &data), &mut scene).unwrap();
    assert!(result.nodes[0].is_none());
    assert_eq!(scene.len(), 7);
    assert_eq!(scene.geometries().len(), 2);
    assert_eq!(scene.materials().len(), 1);
    assert_eq!(scene.geometries()[0].indices, [0, 1, 2, 3, 2, 1]);
    assert_eq!(scene.geometries()[1].indices, [3, 1, 0, 3, 0, 2]);
    assert_eq!(
        scene
            .mesh_refs()
            .iter()
            .map(|r| r.geometry)
            .collect::<Vec<_>>(),
        [NONE, NONE, 0, 1, NONE, 0, 1]
    );
}

#[test]
fn nested_matrix_lights_and_camera() {
    let m = json!({
        "asset":{"version":"2.0"},"extensionsUsed":["KHR_lights_punctual"],
        "extensions":{"KHR_lights_punctual":{"lights":[
            {"type":"point","color":[0.1,0.3,1],"intensity":12,"range":7},
            {"type":"directional","intensity":3},{"type":"spot"}
        ]}},
        "cameras":[{"type":"perspective","perspective":{"yfov":std::f32::consts::FRAC_PI_2,"znear":0.2}}],
        "nodes":[
            {"matrix":[0,0,-2,0, 0,2,0,0, 2,0,0,0, 10,20,30,1],"children":[1,2,3]},
            {"translation":[1,2,3],"camera":0,"extensions":{"KHR_lights_punctual":{"light":0}}},
            {"extensions":{"KHR_lights_punctual":{"light":1}}},
            {"extensions":{"KHR_lights_punctual":{"light":2}}}
        ],"scenes":[{"nodes":[0]}]
    });
    let mut scene = Scene::new();
    let loaded = load(m.to_string().as_bytes(), &mut scene).unwrap();
    scene.update();
    let expected = Vec3::new(16., 24., 28.);
    assert!(
        scene
            .world(loaded.nodes[1].unwrap())
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(expected, 1e-5)
    );
    let c = &loaded.cameras[0];
    assert!(c.position.abs_diff_eq(expected, 1e-5));
    assert!(c.target.abs_diff_eq(expected - Vec3::X, 1e-5));
    assert_eq!((c.fov_y, c.near, c.far, c.aspect), (90., 0.2, 2e6, 1.));
    let Light::Point {
        position,
        intensity,
        distance,
        decay,
        color,
        ..
    } = scene.lights[0]
    else {
        panic!()
    };
    assert!(position.abs_diff_eq(expected, 1e-5));
    assert_eq!(
        (intensity, distance, decay, color),
        (12., 7., 2., Vec3::new(0.1, 0.3, 1.))
    );
    let Light::Directional {
        direction,
        intensity,
        ..
    } = scene.lights[1]
    else {
        panic!()
    };
    assert!(direction.abs_diff_eq(Vec3::X, 1e-5));
    assert_eq!(intensity, 3.);
    assert_eq!(loaded.warnings.len(), 1);
}

#[test]
fn materials_variants_maps_and_uv_transform() {
    let (mut m, mut data) = triangle();
    data.push(0);
    data.extend(floats(&[1., 0., 0., -1.].repeat(3)));
    m["buffers"][0]["byteLength"] = json!(data.len());
    m["bufferViews"]
        .as_array_mut()
        .unwrap()
        .push(json!({"buffer":0,"byteOffset":40,"byteLength":48}));
    m["accessors"]
        .as_array_mut()
        .unwrap()
        .push(json!({"bufferView":2,"count":3,"type":"VEC4","componentType":5126}));
    m["extensionsUsed"] = json!([
        "KHR_materials_unlit",
        "KHR_materials_emissive_strength",
        "KHR_texture_transform"
    ]);
    m["images"] = json!([{"uri":"data:image/png;base64,AQID"}]);
    m["textures"] = json!([{"source":0},{"source":0}]);
    let tex = json!({"index":0,"extensions":{"KHR_texture_transform":{
        "texCoord":1,"rotation":std::f32::consts::FRAC_PI_2,"offset":[0.1,0.2],"scale":[2,3]
    }}});
    m["materials"] = json!([
        {"alphaMode":"MASK","alphaCutoff":0.3,"doubleSided":true,
         "pbrMetallicRoughness":{"baseColorFactor":[0.1,0.2,0.3,0.4],"baseColorTexture":tex,
            "metallicRoughnessTexture":{"index":1},"metallicFactor":0.7,"roughnessFactor":0.2},
         "normalTexture":{"index":0,"scale":0.6,"extensions":tex["extensions"]},
         "occlusionTexture":{"index":1,"strength":0.75,"extensions":tex["extensions"]},
         "emissiveTexture":{"index":1},"emissiveFactor":[0.2,0.4,0.8],
         "extensions":{"KHR_materials_emissive_strength":{"emissiveStrength":2}}},
        {"alphaMode":"BLEND","extensions":{"KHR_materials_unlit":{}},"normalTexture":{"index":0}},
        {"alphaMode":"MASK"}
    ]);
    m["meshes"][0]["primitives"] = json!([
        {"attributes":{"POSITION":0,"TANGENT":2},"material":0},
        {"attributes":{"POSITION":0},"material":0},
        {"attributes":{"POSITION":0,"NORMAL":0},"material":0},
        {"attributes":{"POSITION":0,"COLOR_0":0},"material":0},
        {"attributes":{"POSITION":0},"material":1},
        {"attributes":{"POSITION":0},"material":2}
    ]);
    let mut s = Scene::new();
    let bytes = glb(&m, &data);
    load(&bytes, &mut s).unwrap();
    assert_eq!(s.geometries()[0].ext[1].tangent, [1., 0., 0., -1.]);
    assert_eq!(s.geometries()[3].ext[2].color, [0., 1., 0., 1.]);
    assert_eq!(s.materials().len(), 6);
    let mat = &s.materials()[0];
    assert_eq!(mat.normal_scale, [0.6, 0.6]);
    assert_eq!(s.materials()[1].normal_scale, [0.6, -0.6]);
    assert!(!s.materials()[2].flat_shading);
    assert!(s.materials()[3].vertex_colors);
    assert_eq!(s.materials()[4].shading, Shading::Basic);
    assert_eq!(s.materials()[4].alpha, Alpha::Blend);
    assert!(s.materials()[4].normal_map.is_none());
    assert_eq!(s.materials()[5].alpha, Alpha::Mask(0.5));
    assert_eq!(mat.side, Side::Double);
    assert_eq!(mat.alpha, Alpha::Mask(0.3));
    assert_eq!(mat.color, Vec3::new(0.1, 0.2, 0.3));
    assert_eq!(
        (
            mat.opacity,
            mat.roughness,
            mat.metalness,
            mat.occlusion_strength
        ),
        (0.4, 0.2, 0.7, 0.75)
    );
    assert_eq!(mat.emissive, Vec3::new(0.4, 0.8, 1.6));
    let color = mat.color_map.unwrap();
    let normal = mat.normal_map.unwrap();
    assert_eq!(color.texture, mat.emissive_map.unwrap().texture);
    assert_eq!(normal.texture, mat.metal_rough_map.unwrap().texture);
    assert_eq!(normal, mat.occlusion_map.unwrap());
    assert_eq!(color.uv_set, 1);
    assert_eq!(normal.transform, color.transform);
    let [u, v] = color.transform.map(|[x, y, t]| x * 0.25 + y * 0.5 + t);
    // GLTFLoader r188 matrisi: u = sx·c·x + sy·s·y + tx, v = −sx·s·x + sy·c·y + ty
    assert!((u - 1.6).abs() < 1e-6 && (v + 0.3).abs() < 1e-6);
    let t = s.textures();
    assert_eq!(t.len(), 2);
    assert!(t[0].srgb && !t[1].srgb);
    assert!(Arc::ptr_eq(&t[0].rgba, &t[1].rgba));
    assert_eq!(t[0].sampler, rustgen_core::Sampler::default());
    load(&bytes, &mut s).unwrap();
    assert_eq!(s.materials()[6].color_map.unwrap().texture.0, 2);
    assert_eq!(s.mesh_refs().last().unwrap().material, 11);
}

#[test]
fn sampler_modes() {
    use Filter::{Linear, Nearest};
    for (code, min, mip) in [
        (9728, Nearest, None),
        (9729, Linear, None),
        (9984, Nearest, Some(Nearest)),
        (9985, Linear, Some(Nearest)),
        (9986, Nearest, Some(Linear)),
        (9987, Linear, Some(Linear)),
    ] {
        let (mut m, data) = triangle();
        m["images"] = json!([{"uri":"data:image/png;base64,AQ=="}]);
        m["samplers"] = json!([{"wrapS":33071,"wrapT":33648,"magFilter":9728,"minFilter":code}]);
        m["textures"] = json!([{"source":0,"sampler":0}]);
        m["materials"] = json!([{"normalTexture":{"index":0}}]);
        m["meshes"][0]["primitives"][0]["material"] = json!(0);
        let mut s = Scene::new();
        load(&glb(&m, &data), &mut s).unwrap();
        let sampler = s.textures()[0].sampler;
        assert_eq!(
            (sampler.wrap_u, sampler.wrap_v),
            (Wrap::Clamp, Wrap::Mirror)
        );
        assert_eq!((sampler.mag, sampler.min, sampler.mip), (Nearest, min, mip));
    }
}

#[test]
fn extensions_and_warnings() {
    let (mut m, data) = triangle();
    let names = [
        "KHR_draco_mesh_compression",
        "EXT_meshopt_compression",
        "KHR_texture_basisu",
        "KHR_materials_transmission",
        "VENDOR_new",
    ];
    m["extensionsRequired"] = json!(names);
    m["textures"] = json!([{}]);
    assert!(matches!(parse(&glb(&m,&data)),Err(Error::Unsupported(v)) if v == names));
    m["textures"] = json!([]);
    m["extensionsRequired"] = json!([]);
    m["extensionsUsed"] = json!(["VENDOR_new"]);
    m["animations"] = json!([{"channels":[
        {"sampler":9,"target":{"path":"pointer"}}
    ],"samplers":[]}]);
    m["nodes"] = json!([{"mesh":0,"camera":0,"children":[1]},{}]);
    m["cameras"] =
        json!([{"type":"orthographic","orthographic":{"xmag":1,"ymag":1,"znear":0.1,"zfar":10}}]);
    m["meshes"][0]["primitives"] = json!([
        {"attributes":{"POSITION":0},"targets":[{"POSITION":0,"COLOR_0":0}]},
        {"mode":0,"attributes":{"POSITION":0}},
        {"mode":1,"attributes":{"POSITION":0}}
    ]);
    let mut s = Scene::new();
    let r = load(&glb(&m, &data), &mut s).unwrap();
    assert_eq!(s.geometries().len(), 1);
    assert!(r.cameras.is_empty());
    for keyword in [
        "vendor_new",
        "morph colour",
        "pointer",
        "orthographic",
        "points",
        "lines",
    ] {
        assert!(
            r.warnings
                .iter()
                .any(|w| w.to_lowercase().contains(keyword)),
            "{keyword}"
        );
    }
}

fn counts(scene: &Scene) -> [usize; 5] {
    [
        scene.len(),
        scene.geometries().len(),
        scene.materials().len(),
        scene.textures().len(),
        scene.lights.len(),
    ]
}

#[test]
fn malformed_data_is_atomic() {
    let (m, mut data) = triangle();
    let mut s = Scene::new();
    let good = glb(&m, &data);
    load(&good, &mut s).unwrap();
    let before = counts(&s);
    let mut bad = vec![
        good[..good.len() - 1].to_vec(),
        b"glTF\x02\0\0\0\0\0\0\0".to_vec(),
        m.to_string().into_bytes(),
    ];
    for (path, value) in [
        ("/accessors/0/count", json!(u64::MAX)),
        ("/bufferViews/0/byteLength", json!(u64::MAX)),
        ("/meshes/0/primitives/0/attributes/POSITION", json!(99)),
        ("/accessors/0/bufferView", json!(5)),
        ("/nodes/0/mesh", json!(1u64 << 32)),
        ("/nodes", json!([{},{"children":[1]}])),
        ("/nodes", json!([{"children":[1,1]},{}])),
        (
            "/accessors/0",
            json!({"componentType":5126,"type":"VEC3","count":999999999}),
        ),
        ("/buffers", json!([])),
        (
            "/nodes",
            json!([{"mesh":0,"children":[1]},{"children":[0]}]),
        ),
        ("/nodes", json!([{"children":[5]}])),
        (
            "/nodes",
            json!([{"extensions":{"KHR_lights_punctual":{"light":99}}}]),
        ),
        ("/accessors/1/componentType", json!(5126)),
    ] {
        let mut broken = m.clone();
        *broken.pointer_mut(path).unwrap() = value;
        bad.push(glb(&broken, &data));
    }
    data[37] = 3;
    bad.push(glb(&m, &data));
    let mut late = m.clone();
    late["images"] = json!([{"uri":"data:image/png;base64,AQ=="}]);
    late["textures"] = json!([{"source":0}]);
    late["materials"] = json!([{"normalTexture":{"index":0}}]);
    late["meshes"][0]["primitives"] = json!([
        {"attributes":{"POSITION":0},"material":0},
        {"attributes":{"POSITION":0},"indices":1}
    ]);
    bad.push(glb(&late, &data));
    for (i, bytes) in bad.iter().enumerate() {
        assert!(matches!(load(bytes, &mut s), Err(Error::Invalid(_))), "{i}");
        assert_eq!(counts(&s), before);
    }
    let mut m = m;
    m["images"] = json!([{"uri":"data:image/png;base64,AQ=="}]);
    let doc = parse(&glb(&m, &data)).unwrap();
    for images in [
        vec![],
        vec![DecodedImage {
            width: u32::MAX,
            height: u32::MAX,
            rgba: vec![],
        }],
    ] {
        assert!(matches!(
            doc.instantiate(&mut s, images),
            Err(Error::Image(_))
        ));
        assert_eq!(counts(&s), before);
    }
}

#[test]
fn random_byte_corruption_3000() {
    let (m, data) = triangle();
    let mut bytes = glb(&m, &data);
    load(&bytes, &mut Scene::new()).unwrap();
    let mut seed = 0xa0761d6478bd642fu64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let start = Instant::now();
    for _ in 0..3000 {
        let pos = next() as usize % bytes.len();
        let old = bytes[pos];
        bytes[pos] ^= (1 + next() % 255) as u8;
        let mut s = Scene::new();
        s.add_group(None, Transform::default());
        if load(&bytes, &mut s).is_err() {
            assert_eq!(counts(&s), [1, 0, 0, 0, 0]);
        }
        bytes[pos] = old;
    }
    eprintln!("3000 bozulma: {:?}", start.elapsed());
    assert!(start.elapsed().as_secs_f64() < 20.);
}

#[test]
fn resolver_receives_decoded_names() {
    let (mut m, data) = triangle();
    m["buffers"][0]["uri"] = json!("a%20b.bin");
    m["images"] = json!([{"uri":"resim%2B%C3%A7.jpg"}]);
    let mut names = Vec::new();
    let doc = Document::parse(m.to_string().as_bytes(), &mut |name| {
        names.push(name.to_owned());
        Some(data.clone())
    })
    .unwrap();
    assert_eq!(names, ["a b.bin", "resim+ç.jpg"]);
    assert_eq!(doc.images()[0].mime, "image/jpeg");
    assert!(matches!(
        parse(m.to_string().as_bytes()),
        Err(Error::Missing(_))
    ));
}

#[test]
#[cfg(all(feature = "decode", not(target_arch = "wasm32")))]
fn external_files_and_path_boundary() {
    use rustgen_gltf::{EncodedImage, decode, load_file};
    use std::{fs, io::Cursor};
    let root = std::env::temp_dir().join(format!(
        "rustgen-gltf-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let dir = root.join("model");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("test.gltf");
    let (mut m, data) = triangle();
    fs::write(dir.join("a b.bin"), &data).unwrap();
    fs::write(root.join("outside.bin"), &data).unwrap();
    let image = image::RgbaImage::from_pixel(1, 1, image::Rgba([20, 30, 40, 50]));
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    fs::write(dir.join("a b.png"), png.get_ref()).unwrap();
    let mut jpeg = Cursor::new(Vec::new());
    image::RgbImage::new(1, 1)
        .write_to(&mut jpeg, image::ImageFormat::Jpeg)
        .unwrap();
    assert_eq!(
        decode(&EncodedImage {
            mime: "image/jpeg".into(),
            bytes: jpeg.into_inner()
        })
        .unwrap()
        .rgba[3],
        255
    );
    m["buffers"][0]["uri"] = json!("a%20b.bin");
    m["images"] = json!([{"uri":"a%20b.png"}]);
    m["textures"] = json!([{"source":0}]);
    m["materials"] = json!([{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}]);
    m["meshes"][0]["primitives"][0]["material"] = json!(0);
    fs::write(&path, m.to_string()).unwrap();
    let mut scene = Scene::new();
    load_file(&path, &mut scene).unwrap();
    assert_eq!(&*scene.textures()[0].rgba, pixel().rgba);
    let before = counts(&scene);
    let mut rejected = vec![
        json!("../outside.bin"),
        json!("%2E%2e%2Foutside.bin"),
        json!(dir.join("a b.bin")),
        json!("../model/a%20b.bin"),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("outside.bin"), dir.join("link")).unwrap();
        rejected.push(json!("link"));
    }
    for name in rejected {
        m["buffers"][0]["uri"] = name;
        fs::write(&path, m.to_string()).unwrap();
        assert!(load_file(&path, &mut scene).is_err());
        assert_eq!(counts(&scene), before);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn signed_short_normal_and_unsigned_short_indices() {
    let (mut model, mut bin) = triangle();
    bin.truncate(36);
    bin.extend([2u16, 0, 1].into_iter().flat_map(u16::to_le_bytes));
    bin.extend([0, 0]);
    for _ in 0..3 {
        bin.extend(
            [i16::MIN, 0, i16::MAX, 0]
                .into_iter()
                .flat_map(i16::to_le_bytes),
        );
    }
    model["buffers"][0]["byteLength"] = json!(bin.len());
    model["bufferViews"] = json!([
        {"buffer":0,"byteLength":36},
        {"buffer":0,"byteOffset":36,"byteLength":6},
        {"buffer":0,"byteOffset":44,"byteLength":24,"byteStride":8}
    ]);
    model["accessors"][1]["componentType"] = json!(5123);
    model["accessors"].as_array_mut().unwrap().push(json!({
        "type":"VEC3","componentType":5122,"normalized":true,"bufferView":2,"count":3
    }));
    model["meshes"][0]["primitives"][0]["attributes"]["NORMAL"] = json!(2);
    let mut scene = Scene::new();
    load(&glb(&model, &bin), &mut scene).unwrap();
    let g = &scene.geometries()[0];
    assert_eq!(g.vertices[2].normal, [-1., 0., 1.]);
    assert_eq!(g.indices, [2, 0, 1]);
    assert!(g.ext.is_empty());
    assert!(!scene.materials()[0].flat_shading);
}

#[test]
fn empty_scene_and_deep_tree() {
    let mut scene = Scene::new();
    let mut m = json!({"asset":{"version":"2.0"},"scenes":[{}]});
    load(m.to_string().as_bytes(), &mut scene).unwrap();
    assert_eq!(scene.len(), 1);
    let mut nodes: Vec<_> = (1..10000).map(|i| json!({"children":[i]})).collect();
    nodes.push(json!({}));
    m["nodes"] = Value::Array(nodes);
    m["scenes"][0]["nodes"] = json!([0]);
    load(m.to_string().as_bytes(), &mut scene).unwrap();
    assert_eq!(scene.len(), 10002);
}

/// İki kemikli üçgen: biri kök, öteki 1 birim yukarıda.
fn skinned() -> (Value, Vec<u8>) {
    let (mut m, mut data) = triangle();
    data.truncate(36);
    data.extend([0, 1, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0]); // JOINTS_0, u8
    data.extend(floats(&[1., 1., 0., 0., 2., 0., 0., 0., 0., 0., 0., 0.]));
    let mut inverse = glam::Mat4::IDENTITY.to_cols_array().to_vec();
    inverse.extend(glam::Mat4::from_translation(Vec3::NEG_Y).to_cols_array());
    data.extend(floats(&inverse));
    data.extend(floats(&[0., 0.5, 2.])); // zaman
    data.extend(floats(&[0., 1., 0., 0., 1., 0., 0., 3., 0.])); // konum
    m["buffers"][0]["byteLength"] = json!(data.len());
    let view =
        |offset: usize, length: usize| json!({"buffer":0,"byteOffset":offset,"byteLength":length});
    m["bufferViews"] = json!([
        view(0, 36),
        view(36, 12),
        view(48, 48),
        view(96, 128),
        view(224, 12),
        view(236, 36)
    ]);
    let float = |view: usize, count: usize, kind: &str| json!({"bufferView":view,"componentType":5126,"count":count,"type":kind});
    m["accessors"] = json!([
        m["accessors"][0],
        {"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"},
        float(2, 3, "VEC4"), float(3, 2, "MAT4"), float(4, 3, "SCALAR"), float(5, 3, "VEC3")
    ]);
    m["meshes"][0]["primitives"] =
        json!([{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}]);
    // Kemikler mesh'ten sonra gelir.
    m["nodes"] = json!([{"mesh":0,"skin":0},{"children":[2]},{"translation":[0,1,0]}]);
    m["scenes"] = json!([{"nodes":[0,1]}]);
    m["skins"] = json!([{"joints":[1,2],"inverseBindMatrices":3}]);
    m["animations"] = json!([{"name":"kalk","samplers":[{"input":4,"output":5,"interpolation":"LINEAR"}],
        "channels":[{"sampler":0,"target":{"node":2,"path":"translation"}}]}]);
    (m, data)
}

#[test]
fn skin_and_animation() {
    use rustgen_core::animation::{Channel, Clip, Interpolation, Layer, Mixer, Source};
    let (m, data) = skinned();
    let mut s = Scene::new();
    s.add_skin(Default::default()); // numaralar kaydırılır
    let document = parse(&glb(&m, &data)).unwrap();
    let r = document.instantiate(&mut s, vec![]).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let nodes: Vec<_> = r.nodes.iter().map(|n| n.unwrap()).collect();
    assert_eq!(s.mesh_skin(nodes[0]), Some(r.skins[0]));
    let skin = &s.skins()[r.skins[0].0 as usize];
    assert_eq!(skin.joints, [Some(nodes[1]), Some(nodes[2])]);
    assert_eq!(skin.inverse_bind[1].translation.y, -1.0);
    let v = &s.geometries()[0].skin;
    assert_eq!(
        (v[0].joints, v[0].weights),
        ([0, 1, 0, 0], [0.5, 0.5, 0., 0.])
    );
    assert_eq!(v[1].weights, [1., 0., 0., 0.]);
    assert_eq!(
        (v[2].joints, v[2].weights),
        ([1, 1, 0, 0], [1., 0., 0., 0.])
    ); // toplamı sıfır

    let a = &document.animations()[0];
    assert_eq!(a.name.as_deref(), Some("kalk"));
    let t = &a.tracks[0];
    assert_eq!((t.target, t.channel), (2, Channel::Position));
    assert_eq!(t.interpolation, Interpolation::Linear);
    let mut mixer = Mixer::new();
    let b = mixer.bind(t.target, t.channel);
    let action = mixer.add_action(Arc::new(Clip::new(&a.tracks).unwrap()), vec![b]);
    mixer.set_live(b, Some(glam::Vec4::ZERO));
    mixer.evaluate(&[Layer {
        source: Source::Clip(action, 1.25),
        weight: 1.0,
        additive: false,
    }]);
    mixer.apply(&mut s, 0, |t| r.nodes[t as usize]);
    s.update();
    assert_eq!(s.world(nodes[2]).translation.y, 2.0);
}

#[test]
fn malformed_skins_and_animations_are_atomic() {
    let (good, data) = skinned();
    let edits: [(&str, Value); 9] = [
        ("/skins/0/joints/1", json!(7)),
        ("/skins/0/joints", json!([1])), // köşe ikinci kemiği kullanıyor
        ("/accessors/3/count", json!(1)),
        ("/accessors/3/type", json!("VEC4")),
        ("/accessors/1/componentType", json!(5126)),
        ("/animations/0/samplers/0/input", json!(99)),
        ("/animations/0/samplers/0/output", json!(4)),
        (
            "/animations/0/samplers/0/interpolation",
            json!("CUBICSPLINE"),
        ),
        ("/animations/0/channels/0/target/node", json!(3)),
    ];
    for (path, value) in edits {
        let mut m = good.clone();
        *m.pointer_mut(path).unwrap_or_else(|| panic!("{path}")) = value;
        let mut s = Scene::new();
        assert!(load(&glb(&m, &data), &mut s).is_err(), "{path}");
        assert_eq!((counts(&s), s.skins().len()), ([0; 5], 0), "{path}");
    }
}

/// İki parçalı mesh: ilk parçada seyrek ve yoğun iki hedef, ikincide yalnız konum hedefi.
fn morphed() -> (Value, Vec<u8>) {
    let (mut m, mut data) = triangle();
    data.truncate(36);
    data.extend([2, 0, 0, 0]); // seyrek dizin, u8
    data.extend(floats(&[0., 5., 0.])); // seyrek değer
    data.extend(floats(&[1., 0., 0., 0., 0., 0., 0., 0., 2.])); // yoğun konum
    data.extend(floats(&[0., 0., 1., 0., 0., 1., 0., 0., 1.])); // normal
    data.extend(floats(&[0., 1.])); // zaman
    data.extend([0u8, 255, 255, 0]); // ağırlıklar, normalize edilmiş u8
    m["buffers"][0]["byteLength"] = json!(data.len());
    let view =
        |offset: usize, length: usize| json!({"buffer":0,"byteOffset":offset,"byteLength":length});
    m["bufferViews"] = json!([
        view(0, 36),
        view(36, 3),
        view(40, 12),
        view(52, 36),
        view(88, 36),
        view(124, 8),
        view(132, 4)
    ]);
    m["accessors"] = json!([
        m["accessors"][0],
        {"componentType":5126,"count":3,"type":"VEC3","sparse":{"count":1,
            "indices":{"bufferView":1,"componentType":5121},"values":{"bufferView":2}}},
        {"bufferView":3,"componentType":5126,"count":3,"type":"VEC3"},
        {"bufferView":4,"componentType":5126,"count":3,"type":"VEC3"},
        {"bufferView":5,"componentType":5126,"count":2,"type":"SCALAR"},
        {"bufferView":6,"componentType":5121,"normalized":true,"count":4,"type":"SCALAR"}
    ]);
    m["meshes"][0] = json!({"weights":[0.25,0.5],"primitives":[
        {"attributes":{"POSITION":0,"NORMAL":3},"targets":[{"POSITION":1},{"POSITION":2,"NORMAL":3}]},
        {"attributes":{"POSITION":0},"targets":[{"POSITION":2,"NORMAL":3},{"POSITION":1}]}
    ]});
    m["nodes"] = json!([{"mesh":0},{"mesh":0,"weights":[0.0,1.0]}]);
    m["scenes"] = json!([{"nodes":[0,1]}]);
    m["animations"] = json!([{"samplers":[{"input":4,"output":5}],
        "channels":[{"sampler":0,"target":{"node":1,"path":"weights"}}]}]);
    (m, data)
}

#[test]
fn morph_targets_weights_and_animation() {
    use rustgen_core::animation::{Clip, Layer, Mixer, Source};
    let (m, data) = morphed();
    let mut s = Scene::new();
    let document = parse(&glb(&m, &data)).unwrap();
    let r = document.instantiate(&mut s, vec![]).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(s.geometries().len(), 2);
    let [a, b] = [0, 1].map(|i| s.geometries()[i].morph.as_ref().unwrap());
    assert_eq!((a.targets(), a.stride(), a.deltas().len()), (2, 6, 4 * 6));
    assert_eq!((b.stride(), b.deltas().len()), (3, 3 * 3)); // normalsiz parçada normal hedefi yok
    assert_eq!(a.displace(2, &[0.5, 1.0]).0, Vec3::new(0., 2.5, 2.));
    assert_eq!(a.displace(1, &[0.5, 1.0]).1, Vec3::Z);
    assert_eq!(
        r.morph_nodes.iter().map(|n| n.0).collect::<Vec<_>>(),
        [0, 0, 1, 1]
    );
    assert_eq!(s.morph_weights(r.morph_nodes[1].1), [0.25, 0.5]);
    assert_eq!(s.morph_weights(r.morph_nodes[2].1), [0.0, 1.0]);

    // Düğümün izi bütün parçalarına uygulanır.
    let clip = Arc::new(Clip::new(&document.animations()[0].tracks).unwrap());
    let parts: Vec<_> = r.morph_nodes.iter().filter(|n| n.0 == 1).collect();
    let mut mixer = Mixer::new();
    let mut layers = Vec::new();
    for i in 0..parts.len() as u32 {
        let bindings = clip
            .channels()
            .iter()
            .map(|c| mixer.bind(i, c.1))
            .collect::<Vec<_>>();
        for &b in &bindings {
            mixer.set_live(b, Some(glam::Vec4::ZERO));
        }
        let action = mixer.add_action(clip.clone(), bindings);
        layers.push(Layer {
            source: Source::Clip(action, 0.25),
            weight: 1.0,
            additive: false,
        });
    }
    mixer.evaluate(&layers);
    mixer.apply(&mut s, 0, |t| Some(parts[t as usize].1));
    for (_, id) in &parts {
        assert_eq!(s.morph_weights(*id)[..2], [0.25, 0.75]);
    }
    assert_eq!(s.morph_weights(r.morph_nodes[0].1), [0.25, 0.5]);
}

#[test]
fn malformed_morph_targets_are_atomic() {
    let (good, data) = morphed();
    for (path, value) in [
        ("/accessors/2/count", json!(2)),
        ("/accessors/2/type", json!("VEC2")),
        ("/accessors/1/sparse/count", json!(4)),
        ("/meshes/0/primitives/0/targets/1/POSITION", json!(99)),
        ("/animations/0/samplers/0/output", json!(2)),
        ("/accessors/5/count", json!(3)),
        ("/accessors/5/count", json!(2)), // iki anahtara tek hedef
    ] {
        let mut m = good.clone();
        *m.pointer_mut(path).unwrap_or_else(|| panic!("{path}")) = value;
        let mut s = Scene::new();
        assert!(load(&glb(&m, &data), &mut s).is_err(), "{path}");
        assert_eq!(counts(&s), [0; 5], "{path}");
    }
}

/// Küçük dosya, büyük bellek: ağırlıklar düğüm başına, izler kanal başına açılır.
#[test]
fn expanded_weights_are_bounded() {
    let (good, data) = morphed();
    let mut m = good.clone();
    m["meshes"][0]["weights"] = json!(vec![0.5; 5000]);
    m["nodes"] = json!(vec![json!({"mesh":0}); 3000]);
    m["scenes"] = json!([{"nodes":(0..3000).collect::<Vec<_>>()}]);
    let error = load(&glb(&m, &data), &mut Scene::new()).unwrap_err();
    assert!(format!("{error:?}").contains("weight"), "{error:?}");

    let (mut m, mut data) = (good, data);
    let keys = 1 << 20;
    let at = data.len();
    data.resize(at + keys * 4, 0);
    m["buffers"][0]["byteLength"] = json!(data.len());
    let views = m["bufferViews"].as_array_mut().unwrap();
    views.push(json!({"buffer":0,"byteOffset":at,"byteLength":keys * 4}));
    let accessors = m["accessors"].as_array_mut().unwrap();
    accessors.push(json!({"bufferView":7,"componentType":5126,"count":keys,"type":"SCALAR"}));
    accessors.push(json!({"bufferView":7,"componentType":5121,"count":keys * 3,"type":"SCALAR"}));
    for p in m["meshes"][0]["primitives"].as_array_mut().unwrap() {
        p["targets"] = json!([{"POSITION":1}]);
    }
    m["animations"][0]["samplers"][0] = json!({"input":6,"output":7,"interpolation":"CUBICSPLINE"});
    let channel = m["animations"][0]["channels"][0].clone();
    m["animations"][0]["channels"] = json!(vec![channel; 6]);
    let error = parse(&glb(&m, &data)).err().unwrap();
    assert!(format!("{error:?}").contains("memory"), "{error:?}");
}
