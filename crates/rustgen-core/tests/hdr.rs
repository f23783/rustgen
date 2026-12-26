//! Beklenen değerler three.js r188 `HDRLoader.parse` çıktısıdır. Yeniden üretmek için:
//! `cargo test -p rustgen-core --test hdr -- --ignored write_fixtures` dosyaları
//! `target/tmp/*.hdr` olarak yazar; Node'da `new HDRLoader().parse(readFileSync(f).buffer).data`
//! (küçük dosyada değerler, ötekilerde `fnv`).
use rustgen_core::{EnvironmentMap, hdr::HdrError};

const HEAD: &str = "#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n";

fn file(head: &str, w: usize, h: usize, data: &[u8]) -> Vec<u8> {
    let mut f = format!("{head}\n-Y {h} +X {w}\n").into_bytes();
    f.extend(data);
    f
}

/// 9×2, elle yazılmış: koşu, düz paket, 1'lik koşu ve G→B sınırını aşan koşu.
fn small() -> Vec<u8> {
    #[rustfmt::skip]
    let data = [
        2, 2, 0, 9,
        137, 255,                               // R: 9 kez 255
        3, 0, 1, 128, 129, 200, 2, 77, 78,      // G: 0 1 128 200 77 78 ve
        128 + 12, 64,                           //    3 kez 64; B: 9 kez 64
        9, 0, 100, 112, 120, 128, 136, 143, 144, 255,
        2, 2, 0, 9,
        9, 1, 2, 4, 8, 16, 32, 64, 128, 255,
        128 + 27, 130,                          // G, B ve E tek koşu
    ];
    file(
        "#?RADIANCE\r\n# yorum\r\nEXPOSURE=2.0\r\nGAMMA=2.2 \r\nFORMAT=32-bit_rle_rgbe \r",
        9,
        2,
        &data,
    )
}

fn pixel(x: usize, y: usize) -> [u8; 4] {
    let c = |c: usize| match x % 16 {
        0..8 => (x * 7 + c * 31 + y) as u8,
        _ => (x / 16 + c) as u8,
    };
    [c(0), c(1), c(2), 110 + ((x / 40 + y) % 36) as u8]
}

/// Desenli görüntü. `rle` yanlışsa sıkıştırmasız yazar.
fn pattern(w: usize, h: usize, rle: bool, pixel: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
    let mut data = Vec::new();
    for y in 0..h {
        if !rle {
            data.extend((0..w).flat_map(|x| pixel(x, y)));
            continue;
        }
        data.extend([2, 2, (w >> 8) as u8, w as u8]);
        for c in 0..4 {
            let plane: Vec<u8> = (0..w).map(|x| pixel(x, y)[c]).collect();
            let run = |i: usize| {
                let same = plane[i..].iter().take(127).take_while(|&&v| v == plane[i]);
                same.count()
            };
            let mut i = 0;
            while i < w {
                let n = run(i);
                if n >= 3 {
                    data.extend([128 + n as u8, plane[i]]);
                    i += n;
                } else {
                    let end = (i + 1..w.min(i + 128)).find(|&j| run(j) >= 3);
                    let end = end.unwrap_or(w.min(i + 128));
                    data.push((end - i) as u8);
                    data.extend(&plane[i..end]);
                    i = end;
                }
            }
        }
    }
    file(HEAD.trim_end(), w, h, &data)
}

/// Bütün (bayt, üs) çiftleri.
fn every_value() -> Vec<u8> {
    pattern(256, 256, false, |x, y| {
        [x as u8, 255 - x as u8, x as u8 ^ 85, y as u8]
    })
}

fn fnv(map: &EnvironmentMap) -> u64 {
    let halves = map.texels.as_flattened().iter();
    halves.fold(0xcbf2_9ce4_8422_2325, |h, &v| {
        (h ^ u64::from(v)).wrapping_mul(0x100_0000_01b3)
    })
}

fn fixtures() -> [(&'static str, Vec<u8>, u64); 7] {
    [
        ("small", small(), 0x7639_b07d_5eaa_c051),
        ("every_value", every_value(), 0x0170_72d8_47db_3c29),
        ("w7", pattern(7, 3, false, pixel), 0x8522_e53f_f024_f557),
        ("w8", pattern(8, 3, true, pixel), 0x6ea2_f149_f00c_6e39),
        (
            "w8_flat",
            pattern(8, 3, false, pixel),
            0x6ea2_f149_f00c_6e39,
        ),
        (
            "w32767",
            pattern(32767, 2, true, pixel),
            0x09ee_9ee8_3322_7555,
        ),
        (
            "w32768",
            pattern(32768, 2, false, pixel),
            0xb5a4_7144_a4fa_79f5,
        ),
    ]
}

#[test]
#[ignore = "three.js karşılaştırması için dosya yazar"]
fn write_fixtures() {
    for (name, bytes, _) in fixtures() {
        std::fs::write(format!("{}/{name}.hdr", env!("CARGO_TARGET_TMPDIR")), bytes).unwrap();
    }
}

fn error(bytes: &[u8]) -> HdrError {
    let error = EnvironmentMap::from_hdr(bytes).expect_err("hata beklenirdi");
    assert!(error.to_string().starts_with("hdr: "));
    error
}

#[test]
fn small_file_matches_three_js() {
    let map = EnvironmentMap::from_hdr(&small()).unwrap();
    assert_eq!((map.width, map.height), (9, 2));
    #[rustfmt::skip]
    let expected = [
        [0x0000, 0x0000, 0x0000], [0x0000, 0x0000, 0x0000], [0x0100, 0x0080, 0x0040],
        [0x1c00, 0x1a46, 0x1404], [0x3c00, 0x34d4, 0x3404], [0x5c00, 0x54e4, 0x5404],
        [0x7800, 0x7004, 0x7004], [0x7bff, 0x7404, 0x7404], [0x7bff, 0x7bff, 0x7bff],
        [0x2404, 0x4014, 0x4014], [0x2804, 0x4014, 0x4014], [0x2c04, 0x4014, 0x4014],
        [0x3004, 0x4014, 0x4014], [0x3404, 0x4014, 0x4014], [0x3804, 0x4014, 0x4014],
        [0x3c04, 0x4014, 0x4014], [0x4004, 0x4014, 0x4014], [0x4400, 0x4014, 0x4014],
    ];
    assert_eq!(map.texels[..], expected.map(|[r, g, b]| [r, g, b, 0x3c00]));
}

/// Bütün (bayt, üs) çiftleri ve 7, 8, 32767, 32768 genişlikleri.
#[test]
fn hashes_match_three_js() {
    for (name, bytes, hash) in fixtures() {
        let map = EnvironmentMap::from_hdr(&bytes).unwrap();
        assert_eq!(fnv(&map), hash, "{name}");
        // Fazla baytlar sonucu değiştirmez.
        let longer = [&bytes[..], &[2, 2, 0]].concat();
        assert_eq!(fnv(&EnvironmentMap::from_hdr(&longer).unwrap()), hash);
    }
}

/// 8'den dar ve 32767'den geniş görüntü, RLE gibi başlasa da düzdür.
#[test]
fn width_limits_decide_the_encoding() {
    for (w, flat) in [(7, true), (8, false), (32767, false), (32768, true)] {
        let mut data = vec![0; 4 * w];
        data[..4].copy_from_slice(&[2, 2, (w >> 8) as u8 & 0x7f, w as u8]);
        let result = EnvironmentMap::from_hdr(&file(HEAD.trim_end(), w, 1, &data));
        assert_eq!(result.is_ok(), flat, "{w}");
        if !flat {
            assert_eq!(result.unwrap_err(), HdrError::BadRun { row: 0 });
        }
    }
}

#[test]
fn header_rules() {
    let data = [128, 64, 32, 129].repeat(6);
    let ok = |head: &str| EnvironmentMap::from_hdr(&[head.as_bytes(), &data].concat()).unwrap();
    let plain = ok("#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 3\n");
    assert_eq!((plain.width, plain.height), (3, 2));
    for head in [
        "#?RADIANCE\r\nFORMAT=32-bit_rle_rgbe\r\n\r\n-Y 2 +X 3\r\n",
        "#?RADIANCE\n#\nEXPOSURE=8\nGAMMA=2\nVIEW=x y\n FORMAT=32-bit_rle_rgbe  \n\t-Y  2 +X 3 \n",
        "#?RADIANCE\n-Y 2 +X 3\nFORMAT=32-bit_rle_rgbe\n",
    ] {
        assert_eq!(ok(head).texels, plain.texels, "{head:?}");
    }

    let err = |head: &str| error(&[head.as_bytes(), &data].concat());
    assert_eq!(err(""), HdrError::MissingSignature);
    assert_eq!(err("RADIANCE\n"), HdrError::MissingSignature);
    assert_eq!(err("#?RGBE\n\n-Y 2 +X 3\n"), HdrError::MissingFormat);
    assert_eq!(err(HEAD), HdrError::MissingSize);
    assert_eq!(
        err("#?RGBE\nFORMAT=32-bit_rle_xyze\n-Y 2 +X 3\n"),
        HdrError::UnsupportedFormat("32-bit_rle_xyze".into())
    );
    for line in ["+Y 2 +X 3", "-Y 2 -X 3", "+X 3 -Y 2"] {
        assert_eq!(
            err(&format!("{HEAD}{line}\n")),
            HdrError::UnsupportedOrientation(line.into())
        );
    }
    assert_eq!(err(&format!("{HEAD}-Y 0 +X 3\n")), HdrError::EmptyImage);
    // three.js satır sınırı: satır sonu en geç 1152. bayt.
    let long = |n| format!("#?RGBE\n{}\n{}-Y 2 +X 3\n", "x".repeat(n), &HEAD[11..]);
    assert_eq!(ok(&long(1151)).texels, plain.texels);
    assert_eq!(err(&long(1152)), HdrError::MissingSize);
}

/// Küçük dosyadaki dev boyut bellek ayrılmadan reddedilir.
#[test]
fn huge_sizes_are_rejected() {
    let rle = [2, 2, 0x7f, 0xff, 255, 0, 255, 0];
    let head = HEAD.trim_end();
    assert_eq!(error(&file(head, 32767, 4096, &rle)), HdrError::Truncated);
    assert_eq!(
        error(&file(head, 16384, 8192, &[0; 64])),
        HdrError::Truncated
    );
    assert!(matches!(
        error(&file(head, 16384, 8193, &rle)),
        HdrError::TooLarge { .. }
    ));
    let mut text = HEAD.to_owned();
    text += "-Y 99999999999999999999999 +X 99999999999999999999999\n";
    assert_eq!(
        error(text.as_bytes()),
        HdrError::TooLarge {
            width: u64::MAX,
            height: u64::MAX
        }
    );
}

#[test]
fn broken_scanlines() {
    let head = HEAD.trim_end();
    let row = [2, 2, 0, 8, 128 + 32, 7];
    let two = |second: &[u8]| error(&file(head, 8, 2, &[&row, second].concat()));
    assert!(EnvironmentMap::from_hdr(&file(head, 8, 2, &row.repeat(2))).is_ok());
    // Karışım: RLE başlayan dosyada düz satır, three.js'te de hatadır.
    assert_eq!(two(&[9; 32]), HdrError::BadScanline { row: 1 });
    assert_eq!(two(&[2, 2, 0, 9, 160, 7]), HdrError::BadScanline { row: 1 });
    assert_eq!(two(&[2, 2, 0, 8, 0, 7]), HdrError::BadRun { row: 1 });
    assert_eq!(two(&[2, 2, 0, 8, 161, 7]), HdrError::BadRun { row: 1 });
    assert_eq!(two(&[2, 2, 0, 8, 159, 7, 1]), HdrError::Truncated);
    // Eski RLE: (1, 1, 1, n) önceki pikseli n kez yineler.
    let old = [9, 9, 9, 128, 1, 1, 1, 15];
    assert_eq!(error(&file(head, 8, 2, &old)), HdrError::OldRle);
}

#[test]
fn every_truncation_is_an_error() {
    for bytes in [
        small(),
        pattern(5, 2, false, pixel),
        pattern(70, 3, true, pixel),
    ] {
        EnvironmentMap::from_hdr(&bytes).unwrap();
        for n in 0..bytes.len() {
            error(&bytes[..n]);
        }
    }
}

#[test]
fn random_damage_never_panics() {
    let sources = [
        small(),
        pattern(5, 2, false, pixel),
        pattern(70, 3, true, pixel),
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as usize % n
    };
    let mut accepted = 0;
    for i in 0..5000 {
        let mut bytes = sources[i % sources.len()].clone();
        for _ in 0..=random(4) {
            let at = random(bytes.len());
            match random(4) {
                0 => drop(bytes.remove(at)),
                1 => bytes.insert(at, random(256) as u8),
                2 => bytes[at] = b"0123456789 \n"[random(12)],
                _ => bytes[at] = random(256) as u8,
            }
        }
        if let Ok(map) = EnvironmentMap::from_hdr(&bytes) {
            assert_eq!(map.texels.len(), (map.width * map.height) as usize);
            accepted += 1;
        }
    }
    assert!((500..4500).contains(&accepted), "{accepted}");
}

/// `cargo test --release -p rustgen-core --test hdr -- --ignored --nocapture timing`
#[test]
#[ignore = "süre ölçümü"]
fn timing() {
    let noise = |x: usize, y: usize| {
        let n = (x * 2_654_435_761 + y * 40_503) ^ (x * y);
        [
            n as u8,
            (n >> 5) as u8,
            (n >> 9) as u8,
            120 + (n >> 13) as u8 % 16,
        ]
    };
    for (name, bytes) in [
        ("desen, RLE", pattern(2048, 1024, true, pixel)),
        ("gürültü, RLE", pattern(2048, 1024, true, noise)),
        ("gürültü, düz", pattern(2048, 1024, false, noise)),
    ] {
        let mut times: Vec<_> = (0..21)
            .map(|_| {
                let start = std::time::Instant::now();
                std::hint::black_box(EnvironmentMap::from_hdr(&bytes).unwrap());
                start.elapsed()
            })
            .collect();
        times.sort();
        println!("{name}: ortanca {:?}, en iyi {:?}", times[10], times[0]);
    }
}
