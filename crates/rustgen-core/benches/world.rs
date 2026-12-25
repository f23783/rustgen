use rustgen_core::{
    Scene, Transform,
    glam::{Quat, Vec3},
};
use std::hint::black_box;
use std::time::{Duration, Instant};

fn measure(n: usize, flat: bool) -> (usize, Duration) {
    let mut scene = Scene::with_capacity(n);
    let mut ids = Vec::with_capacity(n);
    let mut dirty = Vec::new();
    for i in 0..n {
        let parent = if flat || i < 1024 {
            None
        } else {
            Some(ids[(i - 1) / 2])
        };
        let t = Transform {
            position: Vec3::new(i as f32, 0.5, 1.0),
            rotation: Quat::from_rotation_y(i as f32 * 0.001),
            scale: Vec3::new(0.9, 1.0, 1.1),
        };
        let id = scene.add_group(parent, t);
        ids.push(id);
        if flat || i % 10 == 0 {
            dirty.push(id);
        }
    }
    scene.update();
    let mut sample = || {
        scene.update_each(&dirty, |_, t| t.position.y += 1.0);
        let start = Instant::now();
        let stats = scene.update();
        let elapsed = start.elapsed();
        black_box(scene.worlds());
        black_box(scene.dirty_ranges());
        (stats.recomputed, elapsed)
    };
    let (ops, _) = sample();
    let mut times = [Duration::ZERO; 9];
    for t in &mut times {
        let (count, elapsed) = sample();
        assert_eq!(count, ops);
        *t = elapsed;
    }
    times.sort_unstable();
    (ops, times[times.len() / 2])
}

fn main() {
    for (n, expected) in [
        (1000, 100),
        (10000, 3331),
        (100000, 56034),
        (1000000, 712682),
    ] {
        let (ops, median) = measure(n, false);
        assert_eq!(ops, expected);
        let ns = median.as_nanos();
        println!(r#"{{"n":{n},"ops":{ops},"ns":{ns}}}"#);
    }
    let (ops, median) = measure(100000, true);
    assert_eq!(ops, 100000);
    eprintln!(
        "Düz 100000, hepsi kirli: ortanca {:.6} ms",
        median.as_secs_f64() * 1000.
    );
}
