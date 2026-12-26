use super::*;

fn destroyed(device: &gpu::Device, queue: &gpu::Queue, texture: &gpu::Texture) -> bool {
    let scope = device.push_error_scope(gpu::ErrorFilter::Validation);
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.clear_texture(texture, &Default::default());
    queue.submit([encoder.finish()]);
    pollster::block_on(scope.pop()).is_some_and(|e| e.to_string().contains("destroyed"))
}

#[test]
fn replaced_cubes_are_destroyed() {
    let instance = gpu::Instance::default();
    let adapter =
        pollster::block_on(instance.request_adapter(&Default::default())).expect("GPU yok");
    let (device, queue) = pollster::block_on(adapter.request_device(&gpu::DeviceDescriptor {
        required_features: gpu::Features::CLEAR_TEXTURE,
        ..Default::default()
    }))
    .unwrap();
    let frame = crate::buffers::Buffers::new(&device).frame;
    let mut all = Environments::new(&device);
    let mut scene = Scene::new();
    let ids = [1, 2, 3]
        .map(|w| scene.add_environment(EnvironmentMap::from_fn(w, 1, |_| glam::Vec3::ONE)));
    let sync = |all: &mut Environments, scene: &Scene| {
        let mut upload = Upload {
            device: &device,
            queue: &queue,
            bytes: 0,
            rebind: false,
        };
        all.sync(scene, &mut upload, gpu::TextureFormat::Rgba8Unorm, &frame);
    };
    let gone = |texture: &gpu::Texture| destroyed(&device, &queue, texture);
    scene.backdrop = Some(Backdrop {
        blurriness: 0.1,
        ..Backdrop::new(ids[0])
    });
    sync(&mut all, &scene);
    let blurred = all.maps[0].1.blurred.as_ref().unwrap().1.texture().clone();
    assert!(!gone(&blurred));
    scene.backdrop.as_mut().unwrap().blurriness = 0.12;
    sync(&mut all, &scene);
    assert!(gone(&blurred), "blurred");
    scene.backdrop = None;
    scene.environment = Some(Environment::new(ids[0]));
    sync(&mut all, &scene);
    let pmrem = |all: &Environments| all.lighting.as_ref().unwrap().map.texture().clone();
    let old = pmrem(&all);
    for id in [ids[1], ids[2]] {
        assert!(!gone(&old));
        scene.environment = Some(Environment::new(id));
        sync(&mut all, &scene);
    }
    assert!(gone(&old), "evicted");
    let old = pmrem(&all);
    sync(&mut all, &Scene::new());
    assert!(gone(&old), "scene change");
}
