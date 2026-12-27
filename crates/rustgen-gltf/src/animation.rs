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
        for channel in list(&animation["channels"])? {
            let target = &channel["target"];
            if !target.is_object() {
                return Err(invalid("Animasyon hedefi"));
            }
            let (kind, dims) = match target["path"].as_str() {
                Some("translation") => (Channel::Position, Dimensions::Vec3),
                Some("rotation") => (Channel::Rotation, Dimensions::Vec4),
                Some("scale") => (Channel::Scale, Dimensions::Vec3),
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
            tracks.push(Track {
                target: node as u32,
                channel: kind,
                interpolation,
                times: reader.read(&sampler["input"], Dimensions::Scalar)?,
                values: reader.read(&sampler["output"], dims)?,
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
