//! glTF animasyonları → `rustgen_core::animation`. Bilinmeyen hedefler uyarıyla atlanır.
use crate::{Error, geometry, invalid};
use gltf::{accessor::Dimensions, json::Value};
use rustgen_core::animation::{Animation, Channel, Interpolation, Track};
use std::{collections::HashMap, sync::Arc};

/// Erişimci numarası → sayıları. Aynı erişimciyi kullanan kanallar belleği paylaşır.
struct Reader<'a> {
    model: &'a gltf::Document,
    views: &'a [&'a [u8]],
    cache: HashMap<(usize, usize), Arc<[f32]>>,
}

impl Reader<'_> {
    fn read(&mut self, index: &Value, dims: Dimensions) -> Result<Arc<[f32]>, Error> {
        let index = index
            .as_u64()
            .ok_or_else(|| invalid("Animasyon erişimcisi"))? as usize;
        let key = (index, dims.multiplicity());
        if let Some(v) = self.cache.get(&key) {
            return Ok(v.clone());
        }
        let a = self.model.accessors().nth(index);
        let a = a.ok_or_else(|| invalid("Animasyon erişimcisi"))?;
        let v: Arc<[f32]> = geometry::floats(&a, self.views, dims)?.into();
        self.cache.insert(key, v.clone());
        Ok(v)
    }
}

pub(super) fn read(
    raw: &Value,
    model: &gltf::Document,
    views: &[&[u8]],
    warnings: &mut Vec<String>,
) -> Result<Vec<Animation>, Error> {
    let list = |v: &Value| match v {
        Value::Null => Ok(Vec::new()),
        Value::Array(v) => Ok(v.clone()),
        _ => Err(invalid("Animasyon listesi")),
    };
    let mut reader = Reader {
        model,
        views,
        cache: HashMap::new(),
    };
    let mut out = Vec::new();
    for animation in &list(raw)? {
        let samplers = list(&animation["samplers"])?;
        let mut tracks = Vec::new();
        // Klip her dört sayıyı tek satıra açar; aynı erişimciyi çok kanal kullanabilir.
        let mut budget = 256usize << 20;
        for channel in list(&animation["channels"])? {
            let target = &channel["target"];
            if !target.is_object() {
                return Err(invalid("Animasyon hedefi"));
            }
            let (kind, dims) = match target["path"].as_str() {
                Some("translation") => (Channel::Position, Dimensions::Vec3),
                Some("rotation") => (Channel::Rotation, Dimensions::Vec4),
                Some("scale") => (Channel::Scale, Dimensions::Vec3),
                Some("weights") => (Channel::Weights(0), Dimensions::Scalar),
                other => {
                    let path = other.unwrap_or("?");
                    warnings.push(format!("Animasyon hedefi atlandı: {path}"));
                    continue;
                }
            };
            // Hedefi olmayan kanal bir eklentinindir; glTF onu yok saymayı ister.
            if target["node"].is_null() {
                continue;
            }
            let node = target["node"].as_u64();
            let node = node.ok_or_else(|| invalid("Animasyon düğümü"))?;
            if node >= model.nodes().len() as u64 {
                return Err(invalid("Animasyon düğümü"));
            }
            let sampler = channel["sampler"]
                .as_u64()
                .and_then(|i| samplers.get(i as usize));
            let sampler = sampler.ok_or_else(|| invalid("Animasyon örnekleyicisi"))?;
            let interpolation = match &sampler["interpolation"] {
                Value::Null => Interpolation::Linear,
                v => match v.as_str() {
                    Some("LINEAR") => Interpolation::Linear,
                    Some("STEP") => Interpolation::Step,
                    Some("CUBICSPLINE") => Interpolation::CubicSpline,
                    _ => return Err(invalid(format!("Ara değer türü {v}"))),
                },
            };
            let times = reader.read(&sampler["input"], Dimensions::Scalar)?;
            let values = reader.read(&sampler["output"], dims)?;
            let mut size = dims.multiplicity();
            if kind == Channel::Weights(0) {
                let mesh = model.nodes().nth(node as usize).and_then(|n| n.mesh());
                let parts = mesh.iter().flat_map(|m| m.primitives());
                size = parts.map(|p| p.morph_targets().len()).max().unwrap_or(0);
                if size == 0 {
                    warnings.push("Morph hedefi olmayan düğümün ağırlık izi atlandı".into());
                    continue;
                }
                let cubic = interpolation == Interpolation::CubicSpline;
                if values.len() != times.len() * size * if cubic { 3 } else { 1 } {
                    return Err(invalid("Ağırlık izinin hedef sayısı"));
                }
            }
            budget = (values.len() / size)
                .checked_mul(size.div_ceil(4) * 16)
                .and_then(|bytes| budget.checked_sub(bytes))
                .ok_or_else(|| invalid("Animasyon bellek sınırı"))?;
            tracks.push(Track {
                target: node as u32,
                channel: kind,
                interpolation,
                times,
                values,
            });
        }
        // Uzunluk ve sıra hatalarını yüklerken bildir.
        rustgen_core::animation::Clip::new(&tracks)
            .map_err(|e| invalid(format!("Animasyon kanalı: {e:?}")))?;
        out.push(Animation {
            name: animation["name"].as_str().map(str::to_owned),
            tracks,
        });
    }
    Ok(out)
}
