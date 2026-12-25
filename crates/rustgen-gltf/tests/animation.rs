//! Animasyonlar yok sayılır; bilinmeyen hedef biçimi geçerli modeli reddettirmez.
use rustgen_core::Scene;

#[test]
fn unknown_animation_targets_do_not_reject_the_model() {
    let json = br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{}],
        "extensionsUsed":["KHR_animation_pointer"],
        "animations":[{"samplers":[],"channels":[{"sampler":0,"target":{"path":"pointer",
        "extensions":{"KHR_animation_pointer":{"pointer":"/nodes/0/translation"}}}}]}]}"#;
    let document = rustgen_gltf::Document::parse(json, &mut |_| None).unwrap();
    let mut scene = Scene::new();
    let loaded = document.instantiate(&mut scene, Vec::new()).unwrap();
    assert_eq!(scene.len(), 2);
    assert!(loaded.warnings.iter().any(|w| w.contains("Animasyon")));
}
