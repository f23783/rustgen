use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextureId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wrap {
    Repeat,
    Clamp,
    Mirror,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    Nearest,
    Linear,
}

/// Varsayılan glTF/three.js `GLTFLoader` ile aynı: tekrar, doğrusal, doğrusal mipmap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sampler {
    pub wrap_u: Wrap,
    pub wrap_v: Wrap,
    pub mag: Filter,
    pub min: Filter,
    /// `None`: mipmap üretilmez ve kullanılmaz.
    pub mip: Option<Filter>,
}
impl Default for Sampler {
    fn default() -> Self {
        Self {
            wrap_u: Wrap::Repeat,
            wrap_v: Wrap::Repeat,
            mag: Filter::Linear,
            min: Filter::Linear,
            mip: Some(Filter::Linear),
        }
    }
}

/// RGBA8, satırlar yukarıdan aşağı, alfa ile çarpılmamış. uv (0,0) ilk pikselin köşesidir (glTF kuralı).
#[derive(Clone, Debug)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
    /// Renk dokularında doğru (renk, ışıma); veri dokularında yanlış (normal, pürüz, örtme).
    pub srgb: bool,
    pub sampler: Sampler,
}
impl Texture {
    /// Panik: boyut sıfırsa ya da `rgba` uzunluğu tutmuyorsa.
    pub fn new(width: u32, height: u32, rgba: impl Into<Arc<[u8]>>, srgb: bool) -> Self {
        let rgba = rgba.into();
        assert!(width > 0 && height > 0, "empty texture");
        assert_eq!(
            rgba.len(),
            width as usize * height as usize * 4,
            "rgba length"
        );
        Self {
            width,
            height,
            rgba,
            srgb,
            sampler: Sampler::default(),
        }
    }
}

/// Malzemenin bir dokuyu nasıl okuduğu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map {
    pub texture: TextureId,
    /// 0: `Vertex::uv`, 1: `VertexExt::uv1`
    pub uv_set: u32,
    /// 2x3, satır öncelikli: `u' = m[0]·(u,v,1)`, `v' = m[1]·(u,v,1)`
    pub transform: [[f32; 3]; 2],
}
impl Map {
    pub fn new(texture: TextureId) -> Self {
        Self {
            texture,
            uv_set: 0,
            transform: [[1., 0., 0.], [0., 1., 0.]],
        }
    }
}
