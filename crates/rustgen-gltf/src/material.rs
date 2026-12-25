use crate::{DecodedImage, Error, geometry::Attributes, invalid};
use glam::Vec3;
use gltf::{
    json::{self, Value},
    material::AlphaMode,
    texture::{MagFilter, MinFilter, WrappingMode},
};
use rustgen_core::{Alpha, Filter, Map, Material, Sampler, Side, Texture, TextureId, Wrap};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct ExtraTransforms {
    normal: Option<json::extensions::texture::TextureTransform>,
    occlusion: Option<json::extensions::texture::TextureTransform>,
}

impl ExtraTransforms {
    // gltf 1.4 yalnız standart texture::Info üzerindeki dönüşümü saklar.
    pub fn read(m: &Value) -> Result<Self, Error> {
        let transform = |name: &str| {
            m[name]["extensions"]
                .get("KHR_texture_transform")
                .map(|t| json::deserialize::from_value(t.clone()).map_err(invalid))
                .transpose()
        };
        Ok(Self {
            normal: transform("normalTexture")?,
            occlusion: transform("occlusionTexture")?,
        })
    }
}

fn sampler(s: gltf::texture::Sampler<'_>) -> Sampler {
    use Filter::{Linear, Nearest};
    let wrap = |mode| match mode {
        WrappingMode::ClampToEdge => Wrap::Clamp,
        WrappingMode::MirroredRepeat => Wrap::Mirror,
        WrappingMode::Repeat => Wrap::Repeat,
    };
    let (min, mip) = match s.min_filter().unwrap_or(MinFilter::LinearMipmapLinear) {
        MinFilter::Nearest => (Nearest, None),
        MinFilter::Linear => (Linear, None),
        MinFilter::NearestMipmapNearest => (Nearest, Some(Nearest)),
        MinFilter::LinearMipmapNearest => (Linear, Some(Nearest)),
        MinFilter::NearestMipmapLinear => (Nearest, Some(Linear)),
        MinFilter::LinearMipmapLinear => (Linear, Some(Linear)),
    };
    Sampler {
        wrap_u: wrap(s.wrap_s()),
        wrap_v: wrap(s.wrap_t()),
        mag: if s.mag_filter() == Some(MagFilter::Nearest) {
            Nearest
        } else {
            Linear
        },
        min,
        mip,
    }
}

pub(super) struct Textures {
    images: Vec<Texture>,
    ids: HashMap<(usize, Sampler, bool), TextureId>,
    first: usize,
    pub textures: Vec<Texture>,
}

impl Textures {
    pub fn new(first: usize, images: Vec<DecodedImage>) -> Result<Self, Error> {
        let images = images
            .into_iter()
            .map(|i| {
                let len = (i.width as usize)
                    .checked_mul(i.height as usize)
                    .and_then(|n| n.checked_mul(4));
                if i.rgba.is_empty() || Some(i.rgba.len()) != len {
                    return Err(Error::Image("Geçersiz RGBA8 boyutu".into()));
                }
                Ok(Texture::new(i.width, i.height, i.rgba, false))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            first,
            images,
            ids: HashMap::new(),
            textures: Vec::new(),
        })
    }

    fn map(
        &mut self,
        texture: gltf::Texture<'_>,
        uv: u32,
        srgb: bool,
        transform: Option<&json::extensions::texture::TextureTransform>,
    ) -> Map {
        let image = texture.source().index();
        let sampler = sampler(texture.sampler());
        let id = self.ids.entry((image, sampler, srgb)).or_insert_with(|| {
            let id = TextureId((self.first + self.textures.len()) as u32);
            self.textures.push(Texture {
                srgb,
                sampler,
                ..self.images[image].clone()
            });
            id
        });
        let mut map = Map::new(*id);
        map.uv_set = uv;
        if let Some(t) = transform {
            apply_transform(&mut map, t.tex_coord, t.offset.0, t.scale.0, t.rotation.0);
        }
        map
    }

    fn info(&mut self, info: gltf::texture::Info<'_>, srgb: bool) -> Map {
        let mut map = self.map(info.texture(), info.tex_coord(), srgb, None);
        if let Some(t) = info.texture_transform() {
            apply_transform(&mut map, t.tex_coord(), t.offset(), t.scale(), t.rotation());
        }
        map
    }

    pub fn material(
        &mut self,
        m: gltf::Material<'_>,
        attr: Attributes,
        extra: &[ExtraTransforms],
    ) -> Material {
        let pbr = m.pbr_metallic_roughness();
        let [r, g, b, opacity] = pbr.base_color_factor();
        let color = Vec3::new(r, g, b);
        let mut out = if m.unlit() {
            Material::basic(color)
        } else {
            Material::standard(color)
        };
        out.opacity = opacity;
        out.side = if m.double_sided() {
            Side::Double
        } else {
            Side::Front
        };
        out.alpha = match m.alpha_mode() {
            AlphaMode::Opaque => Alpha::Opaque,
            AlphaMode::Mask => Alpha::Mask(m.alpha_cutoff().unwrap_or(0.5)),
            AlphaMode::Blend => Alpha::Blend,
        };
        out.flat_shading = attr.flat;
        out.vertex_colors = attr.color;
        out.color_map = pbr.base_color_texture().map(|t| self.info(t, true));
        if !m.unlit() {
            let transforms = m.index().map(|i| &extra[i]);
            out.metalness = pbr.metallic_factor();
            out.roughness = pbr.roughness_factor();
            out.metal_rough_map = pbr
                .metallic_roughness_texture()
                .map(|t| self.info(t, false));
            out.emissive = Vec3::from(m.emissive_factor()) * m.emissive_strength().unwrap_or(1.);
            out.emissive_map = m.emissive_texture().map(|t| self.info(t, true));
            if let Some(t) = m.normal_texture() {
                out.normal_map = Some(self.map(
                    t.texture(),
                    t.tex_coord(),
                    false,
                    transforms.and_then(|e| e.normal.as_ref()),
                ));
                out.normal_scale = [t.scale(); 2];
            }
            if let Some(t) = m.occlusion_texture() {
                out.occlusion_map = Some(self.map(
                    t.texture(),
                    t.tex_coord(),
                    false,
                    transforms.and_then(|e| e.occlusion.as_ref()),
                ));
                out.occlusion_strength = t.strength();
            }
            if !attr.tangent {
                out.normal_scale[1] *= -1.;
            }
        }
        out
    }
}

fn apply_transform(
    map: &mut Map,
    uv: Option<u32>,
    [tx, ty]: [f32; 2],
    [sx, sy]: [f32; 2],
    rotation: f32,
) {
    // glTF sırası: öteleme · döndürme · ölçek. three.js'in setUvTransform'undan farklıdır; GLTFLoader da bunu elle kurar.
    let (s, c) = rotation.sin_cos();
    map.uv_set = uv.unwrap_or(map.uv_set);
    map.transform = [[sx * c, sy * s, tx], [-sx * s, sy * c, ty]];
}
