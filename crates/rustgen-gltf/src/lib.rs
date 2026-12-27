//! glTF 2.0 / GLB → `rustgen_core::Scene`.
mod animation;
mod geometry;
mod material;
mod parse;
mod scene;

const IMAGE_LIMIT: usize = 256 << 20;

use rustgen_core::{NodeId, PerspectiveCamera, Scene, SkinId, animation::Animation};

#[derive(Debug)]
pub enum Error {
    /// Dosya bozuk ya da glTF kurallarına uymuyor
    Invalid(String),
    /// `extensionsRequired` içinde desteklenmeyen eklenti
    Unsupported(Vec<String>),
    /// Dış tampon ya da görüntü bulunamadı
    Missing(String),
    Image(String),
}

/// Dosyadaki sıkıştırılmış görüntü.
#[derive(Clone, Debug)]
pub struct EncodedImage {
    pub mime: String,
    pub bytes: Vec<u8>,
}
/// Çözülmüş RGBA8, alfa ile çarpılmamış.
#[derive(Clone, Debug)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Document {
    model: gltf::Document,
    buffers: Vec<Vec<u8>>,
    images: Vec<EncodedImage>,
    transforms: Vec<material::ExtraTransforms>,
    animations: Vec<Animation>,
    warnings: Vec<String>,
}

fn invalid(reason: impl ToString) -> Error {
    Error::Invalid(reason.to_string())
}

#[derive(Debug)]
pub struct Loaded {
    /// Bütün modelin asıldığı grup
    pub root: NodeId,
    /// glTF düğüm dizini → sahne düğümü (etkin sahnede olmayanlar `None`)
    pub nodes: Vec<Option<NodeId>>,
    /// glTF düğüm adları, `nodes` ile aynı dizinde
    pub node_names: Vec<Option<String>>,
    /// Sahneye eklenen malzemelerin adları, eklenme sırasıyla
    pub material_names: Vec<Option<String>>,
    /// `Scene::lights`'a eklenen her ışığın glTF düğümü
    pub light_nodes: Vec<usize>,
    /// Dünya konumuna yerleştirilmiş perspektif kameralar
    pub cameras: Vec<PerspectiveCamera>,
    /// `cameras` ile aynı sırada glTF düğümleri
    pub camera_nodes: Vec<usize>,
    /// Her glTF iskeletinin sahnedeki numarası
    pub skins: Vec<SkinId>,
    /// Morph hedefli her sahne mesh'i ve glTF düğümü. Çok parçalı mesh'te bir düğümün ağırlık izi hepsine uygulanır.
    pub morph_nodes: Vec<(usize, NodeId)>,
    /// Yok sayılan her özellik için bir satır
    pub warnings: Vec<String>,
}

impl Document {
    /// `resolve`: dış dosyaları (`.bin`, görüntü) göreli adıyla getirir. Veri URI'leri içeride çözülür.
    pub fn parse(
        bytes: &[u8],
        resolve: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<Self, Error> {
        parse::read(bytes, resolve)
    }
    /// Kanalların hedefi (`Track::target`) glTF düğüm numarasıdır; `Loaded::nodes` ile düğüme çevrilir.
    pub fn animations(&self) -> &[Animation] {
        &self.animations
    }
    pub fn images(&self) -> &[EncodedImage] {
        &self.images
    }
    /// `images`: `self.images()` ile aynı sırada. Hata olursa sahne değişmeden kalır.
    pub fn instantiate(
        &self,
        scene: &mut Scene,
        images: Vec<DecodedImage>,
    ) -> Result<Loaded, Error> {
        scene::instantiate(self, scene, images)
    }
}

#[cfg(feature = "decode")]
pub fn decode(image: &EncodedImage) -> Result<DecodedImage, Error> {
    decode_limited(image, IMAGE_LIMIT)
}

#[cfg(feature = "decode")]
fn decode_limited(image: &EncodedImage, remaining: usize) -> Result<DecodedImage, Error> {
    use image::ImageDecoder;
    let error = |e: image::ImageError| Error::Image(e.to_string());
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&image.bytes))
        .with_guessed_format()
        .map_err(|e| Error::Image(e.to_string()))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(IMAGE_LIMIT as u64);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(error)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > (remaining / 4) as u64
        || decoder.total_bytes() > IMAGE_LIMIT as u64
    {
        return Err(Error::Image("Görüntü çok büyük".into()));
    }
    let decoded = image::DynamicImage::from_decoder(decoder).map_err(error)?;
    Ok(DecodedImage {
        width,
        height,
        rgba: decoded.into_rgba8().into_raw(),
    })
}
/// Dosyayı ve yanındaki kaynakları okuyup sahneye ekler.
#[cfg(all(feature = "decode", not(target_arch = "wasm32")))]
pub fn load_file(path: impl AsRef<std::path::Path>, scene: &mut Scene) -> Result<Loaded, Error> {
    use std::{
        fs,
        path::{Component, Path},
    };
    let path = path.as_ref();
    let missing = |_| Error::Missing(path.display().to_string());
    let bytes = fs::read(path).map_err(missing)?;
    let base = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
        .map_err(missing)?;
    let doc = Document::parse(&bytes, &mut |name| {
        let relative = Path::new(name);
        if name.contains(['\\', ':'])
            || relative
                .components()
                .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return None;
        }
        let file = base.join(relative).canonicalize().ok()?;
        if !file.starts_with(&base) || !file.is_file() {
            return None;
        }
        fs::read(file).ok()
    })?;
    let mut remaining = IMAGE_LIMIT;
    let mut images = Vec::new();
    for encoded in doc.images() {
        let decoded = decode_limited(encoded, remaining)?;
        remaining -= decoded.rgba.len();
        images.push(decoded);
    }
    doc.instantiate(scene, images)
}
