use super::*;
use crate::Transform;
use glam::Vec3;

fn track(channel: Channel, interpolation: Interpolation, times: &[f32], values: &[f32]) -> Track {
    Track {
        target: 0,
        channel,
        interpolation,
        times: times.into(),
        values: values.into(),
    }
}
fn rng(seed: u32) -> impl FnMut() -> f32 {
    let mut s = seed;
    move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        s as f32 / u32::MAX as f32
    }
}
fn play(tracks: &[Track]) -> (Mixer, ActionId) {
    let clip = Arc::new(Clip::new(tracks).unwrap());
    let mut m = Mixer::new();
    let bindings = clip.channels().iter().map(|&(t, c)| m.bind(t, c)).collect();
    let id = m.add_action(clip, bindings);
    for b in 0..tracks.len() as u32 {
        m.set_live(b, Some(Vec4::W));
    }
    (m, id)
}
fn layer(action: ActionId, time: f64, weight: f32) -> Layer {
    Layer {
        source: Source::Clip(action, time),
        weight,
        additive: false,
    }
}

/// İmleçli arama, sırası ne olursa olsun baştan taramayla aynı anahtarı bulur.
#[test]
fn seek_equals_a_full_scan() {
    let mut r = rng(3);
    for round in 0..200 {
        let n = 1 + (r() * 40.0) as usize;
        let mut t = 0.0;
        let times: Vec<f32> = (0..n)
            .map(|_| {
                t += (r() * 3.0).floor() * 0.25; // yinelenen anahtarlar da var
                t
            })
            .collect();
        let values = vec![0.0; n * 3];
        let clip = Clip::new(&[track(
            Channel::Position,
            Interpolation::Linear,
            &times,
            &values,
        )]);
        let clip = clip.unwrap();
        let mut cursor = (r() * 50.0) as u32;
        let mut at = 0.0;
        for _ in 0..100 {
            at = if round % 2 == 0 {
                at + r() * 0.3
            } else {
                r() * (t + 1.0) - 0.5
            };
            let at = f64::from(at);
            let want = times.iter().take_while(|&&k| f64::from(k) <= at).count();
            assert_eq!(clip.groups[0].seek(&mut cursor, at), want);
        }
    }
}

#[test]
fn tracks_with_equal_times_share_one_search() {
    let times = [0.0, 1.0, 2.0];
    let p = |v| track(Channel::Position, Interpolation::Linear, &times, &[v; 9]);
    let turn = track(Channel::Rotation, Interpolation::Linear, &times, &[0.5; 12]);
    let other = track(
        Channel::Scale,
        Interpolation::Linear,
        &[0.0, 1.5, 2.0],
        &[1.0; 9],
    );
    let step = track(Channel::Scale, Interpolation::Step, &times, &[1.0; 9]);
    let clip = Clip::new(&[p(1.0), turn, p(2.0), other, step]).unwrap();
    assert_eq!(clip.groups.len(), 3);
    assert_eq!(clip.groups[0].tracks, [1, 0, 2]);
}

#[test]
fn interpolation_kinds_and_ends() {
    let times = [1.0, 2.0];
    let v = [0.0, 0.0, 0.0, 4.0, 8.0, 0.0];
    let at = |i, values: &[f32], t| {
        let (mut m, a) = play(&[track(Channel::Position, i, &times, values)]);
        m.evaluate(&[layer(a, t, 1.0)]);
        m.value(0).xyz()
    };
    let mid = Vec3::new(1.0, 2.0, 0.0);
    assert_eq!(at(Interpolation::Linear, &v, 1.25), mid);
    assert_eq!(at(Interpolation::Step, &v, 1.99), Vec3::ZERO);
    for i in [Interpolation::Linear, Interpolation::Step] {
        assert_eq!(at(i, &v, -5.0), Vec3::ZERO);
        assert_eq!(at(i, &v, 2.0), Vec3::new(4.0, 8.0, 0.0));
    }
    // giriş teğeti, değer, çıkış teğeti; teğetler doğruya eşitse eğri doğrudur
    let line = [
        4., 8., 0., 0., 0., 0., 4., 8., 0., 4., 8., 0., 4., 8., 0., 4., 8., 0.,
    ];
    let got = at(Interpolation::CubicSpline, &line, 1.25);
    assert!((got - mid).length() < 1e-6, "{got}");
    assert_eq!(
        at(Interpolation::CubicSpline, &line, 9.0),
        Vec3::new(4.0, 8.0, 0.0)
    );
}

#[test]
fn slerp_matches_glam_on_both_branches() {
    let mut r = rng(11);
    for i in 0..5000 {
        let mut q = || Quat::from_xyzw(r() - 0.5, r() - 0.5, r() - 0.5, r() - 0.5).normalize();
        let a = q();
        let b = if i % 2 == 0 { q() } else { a.slerp(q(), 0.01) };
        let t = r();
        let got = Quat::from_vec4(slerp(a.into(), b.into(), t));
        assert!(got.angle_between(a.slerp(b, t)) < 2e-3, "{a} {b} {t}");
        assert!((got.length() - 1.0).abs() < 2e-6);
    }
}

#[test]
fn weights_mix_with_the_original_and_additive_layers() {
    let one = |v: f32| track(Channel::Position, Interpolation::Linear, &[0.0], &[v; 3]);
    let mut m = Mixer::new();
    let b = m.bind(0, Channel::Position);
    m.set_live(b, Some(Vec4::ZERO));
    let mut add = |v| m.add_action(Arc::new(Clip::new(&[one(v)]).unwrap()), vec![b]);
    let (x, y, z) = (add(8.0), add(4.0), add(1.0));
    m.evaluate(&[layer(x, 0.0, 0.25), layer(y, 0.0, 0.25)]);
    assert_eq!(m.value(b).x, 3.0); // (8 + 4) / 2, yarısı özgün 0
    m.evaluate(&[
        layer(x, 0.0, 1.0),
        Layer {
            additive: true,
            ..layer(z, 0.0, 0.5)
        },
    ]);
    assert_eq!(m.value(b).x, 8.5);
    let literal = Source::Value(b, Vec4::splat(2.0));
    m.evaluate(&[
        layer(x, 0.0, 0.5),
        Layer {
            source: literal,
            weight: 0.5,
            additive: false,
        },
    ]);
    assert_eq!(m.value(b).x, 5.0);
    m.evaluate(&[layer(x, f64::NAN, 1.0), layer(ActionId(99), 0.0, 1.0)]);
    assert_eq!(m.value(b).x, 0.0);
    m.remove_action(x);
    m.evaluate(&[layer(x, 0.0, 1.0)]);
    assert_eq!(m.value(b).x, 0.0);
}

#[test]
fn apply_writes_only_bound_channels() {
    let mut scene = Scene::new();
    let id = scene.add_group(None, Transform::at(Vec3::new(1.0, 2.0, 3.0)));
    let (mut m, a) = play(&[track(
        Channel::Scale,
        Interpolation::Linear,
        &[0.0],
        &[5.0; 3],
    )]);
    m.evaluate(&[layer(a, 0.0, 1.0)]);
    m.apply(&mut scene, 0, |_| Some(id));
    let t = scene.transform(id);
    let want = (Vec3::new(1.0, 2.0, 3.0), Vec3::splat(5.0));
    assert_eq!((t.position, t.scale), want);
    // Değer değişmiyorsa elle yazılan kalır.
    scene.transform_mut(id).scale = Vec3::ONE;
    let since = m.epoch();
    m.evaluate(&[layer(a, 0.5, 1.0)]);
    m.apply(&mut scene, since, |_| Some(id));
    assert_eq!(scene.transform(id).scale, Vec3::ONE);
}

#[test]
fn malformed_tracks_are_rejected() {
    let bad = |times: &[f32], values: &[f32]| {
        Clip::new(&[track(
            Channel::Position,
            Interpolation::Linear,
            times,
            values,
        )])
        .unwrap_err()
    };
    assert_eq!(bad(&[], &[]), ClipError::Length(0));
    assert_eq!(bad(&[0.0], &[0.0; 4]), ClipError::Length(0));
    assert_eq!(bad(&[1.0, 0.0], &[0.0; 6]), ClipError::Times(0));
    assert_eq!(bad(&[f32::NAN], &[0.0; 3]), ClipError::Times(0));
}

/// Altı hedefli iz iki dörtlüye bölünür, aynı zamanlı konumla aramayı paylaşır.
#[test]
fn weight_tracks_fill_groups_of_four() {
    let times = [0.0, 2.0];
    let key = |k: f32| [1.0, 2.0, 3.0, 4.0, 5.0, 6.0].map(|v: f32| v * k);
    let linear: Vec<f32> = [key(0.0), key(1.0)].concat();
    let cubic: Vec<f32> = [key(9.0), key(0.0), key(0.5), key(0.5), key(1.0), key(9.0)].concat();
    for (kind, values) in [
        (Interpolation::Linear, linear),
        (Interpolation::CubicSpline, cubic),
    ] {
        let mut tracks = vec![track(Channel::Weights(0), kind, &times, &values)];
        if kind == Interpolation::Linear {
            tracks.push(track(
                Channel::Position,
                kind,
                &times,
                &[0., 0., 0., 2., 4., 6.],
            ));
        }
        let clip = Arc::new(Clip::new(&tracks).unwrap());
        assert_eq!(clip.groups.len(), 1);
        let want = [(0, Channel::Weights(0)), (0, Channel::Weights(1))];
        assert_eq!(clip.channels()[..2], want);
        let mut scene = Scene::new();
        let id = scene.add_group(None, Transform::default());
        scene.set_morph_weights(id, 0, &[8.0; 7]).unwrap();
        let mut m = Mixer::new();
        let bind = |&(t, c): &(u32, Channel)| {
            let b = m.bind(t, c);
            m.set_live(b, Some(current(&scene, id, c)));
            b
        };
        let bindings = clip.channels().iter().map(bind).collect();
        let a = m.add_action(clip, bindings);
        m.evaluate(&[layer(a, 1.0, 0.5)]);
        m.apply(&mut scene, 0, |_| Some(id));
        // Yarısı klip, yarısı özgün değer; izin taşımadığı yedinci hedef sıfıra karışır.
        let want = [4.25, 4.5, 4.75, 5.0, 5.25, 5.5, 4.0, 0.0];
        assert_eq!(scene.morph_weights(id), want, "{kind:?}");
    }
    let short = track(
        Channel::Weights(0),
        Interpolation::Linear,
        &times,
        &[0.0; 5],
    );
    assert_eq!(Clip::new(&[short]).unwrap_err(), ClipError::Length(0));
}
