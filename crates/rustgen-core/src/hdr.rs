//! Radiance `.hdr` (RGBE) okuyucusu: three.js r188 `HDRLoader` (HalfFloatType) ile bit bit aynı f16.
//!
//! `EXPOSURE` ve `GAMMA` three.js'te olduğu gibi görüntüye uygulanmaz.
//!
//! three.js'in sessizce bozuk görüntü verdiği yerde burada hata döner: eksik satır ya da piksel,
//! `32-bit_rle_rgbe` dışındaki biçim (three.js XYZE'yi RGB sanır), sıfır boyut, eski RLE.
//! RLE döngüsünün modeli ve ispatları: `.lean-algo/lean/LeanAlgo/Rgbe.lean`.
use crate::environment::{EnvironmentMap, half};
use std::fmt;
use std::sync::Arc;

/// En çok 2^27 piksel (16384×8192; f16 olarak 1 GiB). Doku kenarı sınırı 16384 olan GPU'nun
/// alabileceği en büyük 2:1 harita budur ve bayt sayısı 32 bit adreslemeye (wasm) sığar.
const MAX_PIXELS: u64 = 1 << 27;

/// three.js `fgets`: 1024'ü aşınca duran 128 baytlık parçalar. Satır sonu ilk 9 parçada olmalı.
const MAX_LINE: usize = 1152;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HdrError {
    /// İlk satır `#?PROGRAM` değil.
    MissingSignature,
    /// Başlıkta geçerli `FORMAT=` satırı yok.
    MissingFormat,
    /// `32-bit_rle_rgbe` dışında biçim (ör. `32-bit_rle_xyze`).
    UnsupportedFormat(String),
    /// Başlıkta `-Y N +X M` satırı yok.
    MissingSize,
    /// `-Y N +X M` dışında tarama yönü.
    UnsupportedOrientation(String),
    /// Genişlik ya da yükseklik sıfır.
    EmptyImage,
    /// 2^27 pikselden büyük.
    TooLarge { width: u64, height: u64 },
    /// Dosya, başlıktaki boyutu dolduracak veriyi taşımıyor.
    Truncated,
    /// Piksel tekrarı (1, 1, 1, n) kullanan eski RLE.
    OldRle,
    /// RLE satırının başındaki (2, 2, genişlik) yok ya da genişlik başlıkla aynı değil.
    BadScanline { row: u32 },
    /// RLE paketi sıfır uzunlukta ya da satırdan taşıyor.
    BadRun { row: u32 },
}

impl fmt::Display for HdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingSignature => {
                write!(f, "hdr: the file does not start with the '#?' signature")
            }
            Self::MissingFormat => write!(f, "hdr: no FORMAT line in the header"),
            Self::UnsupportedFormat(name) => {
                write!(f, "hdr: unsupported format {name:?} (only 32-bit_rle_rgbe)")
            }
            Self::MissingSize => write!(f, "hdr: no '-Y N +X M' size line in the header"),
            Self::UnsupportedOrientation(line) => write!(
                f,
                "hdr: unsupported scan direction {line:?} (only '-Y N +X M')"
            ),
            Self::EmptyImage => write!(f, "hdr: width or height is zero"),
            Self::TooLarge { width, height } => {
                write!(
                    f,
                    "hdr: {width}x{height} is too large (at most 2^27 pixels)"
                )
            }
            Self::Truncated => write!(f, "hdr: pixel data is incomplete"),
            Self::OldRle => write!(f, "hdr: the old RLE compression is not supported"),
            Self::BadScanline { row } => {
                write!(
                    f,
                    "hdr: row {row} has a broken RLE header or a different width"
                )
            }
            Self::BadRun { row } => write!(f, "hdr: broken RLE packet in row {row}"),
        }
    }
}
impl std::error::Error for HdrError {}

impl EnvironmentMap {
    /// Radiance `.hdr` dosyası. Girdi güvenilmez olabilir: bozuk veri hata döner, panik yapmaz.
    pub fn from_hdr(bytes: &[u8]) -> Result<Self, HdrError> {
        let (width, height, data) = read_header(bytes)?;
        if width == 0 || height == 0 {
            return Err(HdrError::EmptyImage);
        }
        let pixels = width
            .checked_mul(height)
            .filter(|&n| n <= MAX_PIXELS)
            .ok_or(HdrError::TooLarge { width, height })?;
        let (w, pixels) = (width as usize, pixels as usize);

        // three.js kararı yalnız ilk 4 bayta bakar.
        let rle = (8..=0x7fff).contains(&w) && matches!(data, [2, 2, 0..=0x7f, _, ..]);
        // Bellek ayırmadan önce: bu veri bu boyutu doldurabilir mi?
        if rle {
            check_scanline(data, w, 0)?;
            // Rgbe.lean `image_some`: h·(4 + 2·4w/127) bayttan kısa hiçbir girdi çözülemez.
            if (data.len() as u64) * 127 < height * (4 * 127 + 8 * width) {
                return Err(HdrError::Truncated);
            }
        } else if data.len() < pixels * 4 {
            let old = data.as_chunks().0.iter().any(|p| matches!(p, [1, 1, 1, _]));
            return Err(if old {
                HdrError::OldRle
            } else {
                HdrError::Truncated
            });
        }

        // Doğrudan Arc içine yazılır: Vec → Arc kopyası ve ikinci tampon olmaz.
        let mut texels: Arc<[[u16; 4]]> = std::iter::repeat_n([0; 4], pixels).collect();
        let out = Arc::get_mut(&mut texels).expect("yeni Arc tek sahiplidir");
        let table = half_table();
        let table: &[[u16; 256]; 256] = table.as_slice().try_into().expect("256 üs");
        if rle {
            let mut data = data;
            let mut line = vec![0; 4 * w];
            for (row, out) in out.chunks_exact_mut(w).enumerate() {
                let row = row as u32;
                data = check_scanline(data, w, row)?;
                data = decode_scanline(data, &mut line, row)?;
                let (r, rest) = line.split_at(w);
                let (g, rest) = rest.split_at(w);
                let (b, e) = rest.split_at(w);
                for ((((out, &r), &g), &b), &e) in out.iter_mut().zip(r).zip(g).zip(b).zip(e) {
                    *out = texel([r, g, b, e], table);
                }
            }
        } else {
            for (out, p) in out.iter_mut().zip(data.as_chunks().0) {
                *out = texel(*p, table);
            }
        }
        Ok(Self::new(width as u32, height as u32, texels))
    }
}

/// three.js `RGBEByteToRGBHalf`, bütün (üs, bayt) çiftleri için: çarpım ve kenetleme f64'te,
/// sonra f32'ye, sonra f16'ya. Kurulumu 65 536 kanal çevirmeye eşittir; piksel başına üç bakış kalır.
fn half_table() -> Vec<[u16; 256]> {
    let row = |e: i32| {
        let scale = 2f64.powi(e - 128) / 255.0;
        std::array::from_fn(|c| half((c as f64 * scale).min(65504.0) as f32))
    };
    (0..256).map(row).collect()
}

#[inline]
fn texel([r, g, b, e]: [u8; 4], table: &[[u16; 256]; 256]) -> [u16; 4] {
    let row = &table[e as usize];
    [row[r as usize], row[g as usize], row[b as usize], 0x3c00]
}

/// Satır başındaki (2, 2, genişlik) dörtlüsünü sınar, gerisini döndürür.
fn check_scanline(data: &[u8], width: usize, row: u32) -> Result<&[u8], HdrError> {
    let (head, rest) = data.split_first_chunk::<4>().ok_or(HdrError::Truncated)?;
    if head[..2] != [2, 2] || usize::from(u16::from_be_bytes([head[2], head[3]])) != width {
        return Err(HdrError::BadScanline { row });
    }
    Ok(rest)
}

/// Rgbe.lean `decode`: `line`'ı tam doldurur, okunmamış girdiyi döndürür. three.js gibi bir paket
/// iki kanalın sınırını aşabilir.
fn decode_scanline<'a>(
    mut data: &'a [u8],
    line: &mut [u8],
    row: u32,
) -> Result<&'a [u8], HdrError> {
    let mut at = 0;
    while at < line.len() {
        let (&code, rest) = data.split_first().ok_or(HdrError::Truncated)?;
        let run = code > 128;
        let count = usize::from(if run { code - 128 } else { code });
        let out = line[at..]
            .get_mut(..count)
            .filter(|out| !out.is_empty())
            .ok_or(HdrError::BadRun { row })?;
        if run {
            let (&value, rest) = rest.split_first().ok_or(HdrError::Truncated)?;
            out.fill(value);
            data = rest;
        } else {
            let (literal, rest) = rest.split_at_checked(count).ok_or(HdrError::Truncated)?;
            out.copy_from_slice(literal);
            data = rest;
        }
        at += count;
    }
    Ok(data)
}

/// (genişlik, yükseklik, piksel verisi). three.js gibi FORMAT ve boyutun ikisi de görülünce biter.
fn read_header(bytes: &[u8]) -> Result<(u64, u64, &[u8]), HdrError> {
    let (first, mut rest) = read_line(bytes).ok_or(HdrError::MissingSignature)?;
    if !matches!(first, [b'#', b'?', c, ..] if !is_space(*c)) {
        return Err(HdrError::MissingSignature);
    }
    let (mut format, mut size, mut orientation) = (None, None, None);
    while format.is_none() || size.is_none() {
        let Some((line, next)) = read_line(rest) else {
            break;
        };
        rest = next;
        if line.starts_with(b"#") {
            continue;
        }
        let mut words = line.split(|&c| is_space(c)).filter(|w| !w.is_empty());
        let words = [(); 5].map(|()| words.next());
        match words {
            [Some(word), None, ..] => {
                if let Some(name @ [_, ..]) = word.strip_prefix(b"FORMAT=") {
                    format = Some(name);
                }
            }
            [Some(a), Some(n), Some(b), Some(m), None] => {
                if let (Some(n), Some(m)) = (number(n), number(m)) {
                    if (a, b) == (b"-Y", b"+X") {
                        size = Some((m, n));
                    } else if is_axis(a) && is_axis(b) {
                        orientation = Some(line);
                    }
                }
            }
            _ => {}
        }
    }
    let text = |s: &[u8]| String::from_utf8_lossy(s).trim().to_owned();
    let (width, height) = match (size, orientation) {
        (Some(size), _) => size,
        (None, Some(line)) => return Err(HdrError::UnsupportedOrientation(text(line))),
        (None, None) => return Err(HdrError::MissingSize),
    };
    match format.ok_or(HdrError::MissingFormat)? {
        b"32-bit_rle_rgbe" => Ok((width, height, rest)),
        other => Err(HdrError::UnsupportedFormat(text(other))),
    }
}

/// `\n`'e kadar (hariç) satır ve gerisi; satır sonu yoksa ya da satır çok uzunsa `None`.
fn read_line(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = bytes.iter().take(MAX_LINE).position(|&c| c == b'\n')?;
    Some((&bytes[..end], &bytes[end + 1..]))
}

/// JavaScript `\s`'in tek baytlık karakterleri. `\r` de içinde: CRLF ayrıca ele alınmaz.
fn is_space(c: u8) -> bool {
    matches!(c, b'\t'..=b'\r' | b' ' | 0xa0)
}

fn is_axis(word: &[u8]) -> bool {
    matches!(word, [b'+' | b'-', b'X' | b'Y'])
}

/// Yalnız rakamlar; taşan sayı u64::MAX'ta kalır ve sonra `TooLarge` olur.
fn number(word: &[u8]) -> Option<u64> {
    word.iter().try_fold(0u64, |n, c| {
        c.is_ascii_digit()
            .then(|| n.saturating_mul(10).saturating_add(u64::from(c - b'0')))
    })
}
