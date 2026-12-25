//! glTF 2.0 / GLB → `ucgen_core::Scene`.
use ucgen_core::{NodeId, PerspectiveCamera, Scene};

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

pub struct Document {/* özel */}

#[derive(Debug)]
pub struct Loaded {
    /// Bütün modelin asıldığı grup
    pub root: NodeId,
    /// glTF düğüm dizini → sahne düğümü (etkin sahnede olmayanlar `None`)
    pub nodes: Vec<Option<NodeId>>,
    /// Dünya konumuna yerleştirilmiş perspektif kameralar
    pub cameras: Vec<PerspectiveCamera>,
    /// Yok sayılan her özellik için bir satır
    pub warnings: Vec<String>,
}

impl Document {
    /// `resolve`: dış dosyaları (`.bin`, görüntü) göreli adıyla getirir. Veri URI'leri içeride çözülür.
    pub fn parse(
        bytes: &[u8],
        resolve: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<Self, Error> {
        todo!()
    }
    pub fn images(&self) -> &[EncodedImage] {
        todo!()
    }
    /// `images`: `self.images()` ile aynı sırada. Hata olursa sahne değişmeden kalır.
    pub fn instantiate(
        &self,
        scene: &mut Scene,
        images: Vec<DecodedImage>,
    ) -> Result<Loaded, Error> {
        todo!()
    }
}

#[cfg(feature = "decode")]
pub fn decode(image: &EncodedImage) -> Result<DecodedImage, Error> {
    todo!()
}
/// Dosyayı ve yanındaki kaynakları okuyup sahneye ekler.
#[cfg(all(feature = "decode", not(target_arch = "wasm32")))]
pub fn load_file(path: impl AsRef<std::path::Path>, scene: &mut Scene) -> Result<Loaded, Error> {
    todo!()
}
