//! Bir glTF/GLB dosyasını okur, sahne sayılarını ve süreyi yazar: `cargo run --example bilgi -- model.glb`
fn main() {
    for path in std::env::args().skip(1) {
        let mut scene = rustgen_core::Scene::new();
        let start = std::time::Instant::now();
        match rustgen_gltf::load_file(&path, &mut scene) {
            Ok(loaded) => println!(
                "{path}: {} düğüm, {} geometri, {} malzeme, {} doku, {} ışık, {:.0} ms, uyarılar {:?}",
                scene.len(),
                scene.geometries().len(),
                scene.materials().len(),
                scene.textures().len(),
                scene.lights.len(),
                start.elapsed().as_secs_f64() * 1e3,
                loaded.warnings
            ),
            Err(e) => println!("{path}: HATA {e:?}"),
        }
    }
}
