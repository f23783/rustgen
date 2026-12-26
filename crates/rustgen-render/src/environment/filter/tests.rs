use super::*;
use rustgen_core::environment::half;

fn positive_half(h: u16) -> f64 {
    assert!(h < 0x7c00, "negative or nonfinite half {h:x}");
    let exponent = i32::from(h >> 10);
    let fraction = f64::from(h & 1023) / 1024.;
    if exponent == 0 {
        fraction * 2f64.powi(-14)
    } else {
        (1. + fraction) * 2f64.powi(exponent - 15)
    }
}

// Mean and variance of the two hemispheres, peak of a small HDR emitter.
// Read real mip texels, before tone conversion or clamping to the display.
fn measure(
    device: &gpu::Device,
    queue: &gpu::Queue,
    cube: &gpu::Texture,
    level: u32,
) -> (f64, f64, f64) {
    let n = cube.width() >> level;
    let stride = (n * 8).next_multiple_of(gpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&gpu::BufferDescriptor {
        label: Some("read PMREM"),
        size: u64::from(stride * n * 6),
        usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        gpu::TexelCopyTextureInfo {
            mip_level: level,
            ..cube.as_image_copy()
        },
        gpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: gpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(n),
            },
        },
        gpu::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 6,
        },
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(gpu::MapMode::Read, .., |r| r.unwrap());
    device.poll(gpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.get_mapped_range(..).unwrap();
    let mut sum = 0.;
    let mut squares = 0.;
    let mut peak = 0u16;
    for row in data.chunks_exact(stride as usize) {
        let texels: &[[u16; 4]] = bytemuck::cast_slice(&row[..n as usize * 8]);
        for &[r, g, b, a] in texels {
            let red = positive_half(r);
            sum += red;
            squares += red * red;
            peak = peak.max(g);
            assert!(b < 0x7c00 && a == half(1.));
        }
    }
    let count = f64::from(n * n * 6);
    let mean = sum / count;
    (mean, squares / count - mean * mean, positive_half(peak))
}

#[test]
fn hdr_4k_mip_energy_and_contrast() {
    let instance = gpu::Instance::default();
    let adapter =
        pollster::block_on(instance.request_adapter(&Default::default())).expect("GPU yok");
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut texels = vec![[0, half(1.), 0, half(1.)]; 4096 * 2048];
    for (y, row) in texels.as_chunks_mut::<4096>().0.iter_mut().enumerate() {
        if y < 1024 {
            for texel in row.iter_mut() {
                texel[0] = half(1.);
            }
        }
        if (1016..1032).contains(&y) {
            for texel in &mut row[2040..2056] {
                texel[1] = half(1000.);
            }
        }
    }
    let map = EnvironmentMap::new(4096, 2048, texels);
    let image = panorama(
        &mut Upload {
            device: &device,
            queue: &queue,
            bytes: 0,
            rebind: false,
        },
        &map,
    );
    let mut filter = Filter::new(&device);
    let mut bake = filter.begin(&device);
    let source = bake.project(&image, lighting_size(map.width), false);
    let pmrem = bake.pmrem(&source);
    bake.submit(&queue);
    image.destroy();
    assert_eq!(source.mip_level_count(), 11);
    assert_eq!(pmrem.texture().mip_level_count(), 8);
    let (mean, mut variance, peak) = measure(&device, &queue, &source, 0);
    assert!((mean - 0.5).abs() < 0.001 && peak > 990.);
    for mip in 0..8 {
        let (energy, contrast, sun) = measure(&device, &queue, pmrem.texture(), mip);
        assert!((energy - mean).abs() < 0.005, "mip {mip}, mean {energy}");
        assert!(
            contrast <= variance + 0.0001,
            "mip {mip}, contrast {contrast} vs {variance}"
        );
        assert!((0.99..=1001.).contains(&sun));
        variance = contrast;
    }
    assert!(variance < 0.13);
}

#[test]
fn sharp_cube_follows_the_height_only_for_wide_maps() {
    for (w, h, size) in [
        (1024, 512, 512),
        (8192, 4096, 4096),
        (8, 8192, 256),
        (1, 1, 1),
    ] {
        assert_eq!(sharp_size(w, h), size);
    }
}
