//! Kare animasyonu: klip örnekleme ve karıştırma. Formüller three.js r188 `Interpolant`, `PropertyMixer` ve `GLTFCubicSplineInterpolant`.
//! Zamanı, döngüyü ve ağırlığı çağıran belirler; burası yalnız "şu klipler şu anda, şu ağırlıkla" sorusunu yanıtlar.
use crate::{NodeId, Scene, trig::sin_cos};
use glam::{Quat, Vec4, Vec4Swizzles};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Position,
    Rotation,
    Scale,
    /// Dört morph ağırlığı: `4k`'dan başlayan. İzde ilk dörtlüyü gösterir; iz hepsini taşır.
    Weights(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Interpolation {
    Step,
    Linear,
    /// glTF: her anahtarda giriş teğeti, değer, çıkış teğeti
    CubicSpline,
}
impl Interpolation {
    /// Anahtar başına değer satırı.
    fn rows(self) -> usize {
        if self == Self::CubicSpline { 3 } else { 1 }
    }
}

/// Bir hedefin bir özelliğinin anahtarları.
#[derive(Clone, Debug)]
pub struct Track {
    /// Hedefin sırası: glTF'te düğüm numarası
    pub target: u32,
    pub channel: Channel,
    pub interpolation: Interpolation,
    /// Artan, saniye
    pub times: Arc<[f32]>,
    /// Anahtar başına konum/ölçekte 3, dönüşte 4, ağırlıkta hedef sayısı kadar sayı; `CubicSpline`'da üç katı
    pub values: Arc<[f32]>,
}

#[derive(Clone, Debug)]
pub struct Animation {
    pub name: Option<String>,
    pub tracks: Vec<Track>,
}

/// Zaman dizisi ortak kanallar: tek arama, bitişik değer satırları.
#[derive(Debug)]
struct Group {
    interpolation: Interpolation,
    times: Arc<[f32]>,
    /// Klip kanalları; önce dönüşler
    tracks: Vec<u32>,
    rotations: usize,
    /// Satır başına `tracks.len()` değer; `CubicSpline`'da anahtar başına üç satır
    rows: Vec<Vec4>,
}

/// Örneklemeye hazır klip. Kanal sırası `new`'e verilen sıradır; ağırlık izi her dört hedefte bir kanal açar.
#[derive(Debug)]
pub struct Clip {
    groups: Vec<Group>,
    channels: Vec<(u32, Channel)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipError {
    /// Anahtar yok ya da değer sayısı tutmuyor; kanalın sırası
    Length(usize),
    /// Zaman sonlu değil ya da azalıyor
    Times(usize),
}

impl Clip {
    pub fn new(tracks: &[Track]) -> Result<Self, ClipError> {
        /// Bir izin tek `Vec4`'e sığan parçası.
        struct Column<'a> {
            track: &'a Track,
            size: usize,
            part: std::ops::Range<usize>,
            channel: u32,
        }
        let mut groups: Vec<(Group, Vec<Column<'_>>)> = Vec::new();
        let mut channels = Vec::new();
        for (i, t) in tracks.iter().enumerate() {
            let rows = t.times.len() * t.interpolation.rows();
            let size = match t.channel {
                Channel::Rotation => 4,
                Channel::Position | Channel::Scale => 3,
                Channel::Weights(_) => t.values.len().checked_div(rows).unwrap_or(0),
            };
            if rows == 0 || size == 0 || t.values.len() != rows * size {
                return Err(ClipError::Length(i));
            }
            if !t.times.iter().all(|t| t.is_finite()) || !t.times.is_sorted() {
                return Err(ClipError::Times(i));
            }
            // Aynı dizi çoğu zaman aynı bellektir; içerik yalnız uzunluk ve uçlar tutarsa karşılaştırılır.
            let same = |(g, _): &(Group, _)| {
                g.interpolation == t.interpolation
                    && (Arc::ptr_eq(&g.times, &t.times)
                        || g.times.len() == t.times.len()
                            && g.times[0] == t.times[0]
                            && g.times == t.times)
            };
            let at = groups.iter().rposition(same).unwrap_or_else(|| {
                let group = Group {
                    interpolation: t.interpolation,
                    times: t.times.clone(),
                    tracks: Vec::new(),
                    rotations: 0,
                    rows: Vec::new(),
                };
                groups.push((group, Vec::new()));
                groups.len() - 1
            });
            for start in (0..size).step_by(4) {
                groups[at].1.push(Column {
                    track: t,
                    size,
                    part: start..size.min(start + 4),
                    channel: channels.len() as u32,
                });
                let channel = match t.channel {
                    Channel::Weights(first) => Channel::Weights(first + start as u32 / 4),
                    other => other,
                };
                channels.push((t.target, channel));
            }
        }
        let groups = groups.into_iter().map(|(mut g, mut columns)| {
            columns.sort_by_key(|c| c.track.channel != Channel::Rotation);
            g.rotations = columns.partition_point(|c| c.track.channel == Channel::Rotation);
            g.tracks = columns.iter().map(|c| c.channel).collect();
            let width = columns.len();
            g.rows = vec![Vec4::ZERO; g.times.len() * g.interpolation.rows() * width];
            for (at, c) in columns.iter().enumerate() {
                for (row, v) in c.track.values.chunks_exact(c.size).enumerate() {
                    let v = &v[c.part.clone()];
                    g.rows[row * width + at].as_mut()[..v.len()].copy_from_slice(v);
                }
            }
            g
        });
        Ok(Self {
            groups: groups.collect(),
            channels,
        })
    }
    /// Kanal başına hedef ve özellik.
    pub fn channels(&self) -> &[(u32, Channel)] {
        &self.channels
    }
}

/// three.js `Quaternion.slerpFlat`: kısa yol; açı küçükse doğrusal ve birim boya getirilmiş.
fn slerp(a: Vec4, b: Vec4, t: f32) -> Vec4 {
    // Dik dördeylerde yay seçimi işarete bakar; f32 toplamı işareti çevirebilir.
    let dot = a.as_dvec4().dot(b.as_dvec4()) as f32;
    let b = if dot < 0.0 { -b } else { b };
    let dot = dot.abs();
    if dot < 0.9995 {
        let theta = dot.acos();
        let ([s, u, whole, _], _) = sin_cos([(1.0 - t) * theta, t * theta, theta, 0.0]);
        return (a * s + b * u) / whole;
    }
    let mixed = a * (1.0 - t) + b * t;
    mixed * mixed.length_recip()
}

fn multiply(a: Vec4, b: Vec4) -> Vec4 {
    Vec4::from(Quat::from_vec4(a) * Quat::from_vec4(b))
}

impl Group {
    /// `t`'den büyük ilk anahtar. İmleç ileri oynatmada toplam en çok anahtar sayısı kadar yürür (`LeanAlgo/Anim.lean`).
    fn seek(&self, cursor: &mut u32, t: f64) -> usize {
        let times = &self.times;
        let passed = |i: usize| f64::from(times[i]) <= t;
        let mut i = (*cursor as usize).min(times.len());
        if i > 0 && !passed(i - 1) {
            i = 0; // geri sarma ve döngü
        }
        let near = (i + 3).min(times.len());
        while i < near && passed(i) {
            i += 1;
        }
        if i == near {
            i += times[i..].partition_point(|&k| f64::from(k) <= t);
        }
        *cursor = i as u32;
        i
    }

    /// Her kanalın `t` anındaki değerini sırasıyla `out(sütun, dönüş mü, değer)`'e verir.
    fn sample(&self, cursor: &mut u32, t: f64, mut out: impl FnMut(usize, bool, Vec4)) {
        let width = self.tracks.len();
        let next = self.seek(cursor, t);
        let cubic = self.interpolation == Interpolation::CubicSpline;
        let row = |key: usize, part: usize| {
            let row = if cubic { key * 3 + part } else { key };
            &self.rows[row * width..][..width]
        };
        let last = self.times.len();
        if next == 0 || next == last || self.interpolation == Interpolation::Step {
            let row = row(next.max(1) - 1, 1);
            for (i, &v) in row.iter().enumerate() {
                out(i, i < self.rotations, v);
            }
            return;
        }
        let (t0, t1) = (self.times[next - 1], self.times[next]);
        let p = ((t - f64::from(t0)) / (f64::from(t1) - f64::from(t0))) as f32;
        if cubic {
            let (value0, out0) = (row(next - 1, 1), row(next - 1, 2));
            let (in1, value1) = (row(next, 0), row(next, 1));
            let (p2, p3) = (p * p, p * p * p);
            let s2 = -2.0 * p3 + 3.0 * p2;
            let s3 = p3 - p2;
            let (s0, s1) = (1.0 - s2, s3 - p2 + p);
            for i in 0..width {
                let v = value0[i] * s0
                    + out0[i] * (s1 * (t1 - t0))
                    + value1[i] * s2
                    + in1[i] * (s3 * (t1 - t0));
                let rotation = i < self.rotations;
                out(
                    i,
                    rotation,
                    if rotation { v.normalize_or(Vec4::W) } else { v },
                );
            }
            return;
        }
        let (a, b) = (row(next - 1, 0), row(next, 0));
        for i in 0..self.rotations {
            out(i, true, slerp(a[i], b[i], p));
        }
        for i in self.rotations..width {
            out(i, false, a[i] * (1.0 - p) + b[i] * p);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActionId(pub u32);

/// Bir katmanın kaynağı.
#[derive(Clone, Copy, Debug)]
pub enum Source {
    /// Klip ve içindeki an (saniye). f64: basamaklı izler anahtara yuvarlamayla erken geçmesin.
    Clip(ActionId, f64),
    /// Çağıranın hesapladığı tek bağ değeri
    Value(u32, Vec4),
}

/// Bir kaynağın şu andaki payı. Katmanlar verilen sırayla karışır.
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub source: Source,
    /// 0'dan büyük
    pub weight: f32,
    /// Öteki katmanların üstüne eklenir (three.js `AdditiveAnimationBlendMode`)
    pub additive: bool,
}

struct Action {
    clip: Arc<Clip>,
    /// Klip kanalı → bağ; `NONE` atlanır
    bindings: Vec<u32>,
    cursors: Vec<u32>,
}

/// Bir hedefin bir özelliği. Katmanların toplam ağırlığı 1'den azsa kalanı `original` doldurur.
#[derive(Clone, Copy)]
struct Binding {
    target: u32,
    channel: Channel,
    live: bool,
    weight: f32,
    extra_weight: f32,
    value: Vec4,
    extra: Vec4,
    original: Vec4,
    previous: Vec4,
    /// Değerin en son değiştiği hesap
    changed: u32,
}

const NONE: u32 = u32::MAX;

/// three.js `AnimationMixer`'ın hesap kısmı.
#[derive(Default)]
pub struct Mixer {
    actions: Vec<Option<Action>>,
    bindings: Vec<Binding>,
    epoch: u32,
}

impl Mixer {
    pub fn new() -> Self {
        Self::default()
    }
    /// Yeni bağın sırası. `set_live` ile açılana kadar hesaba girmez.
    pub fn bind(&mut self, target: u32, channel: Channel) -> u32 {
        self.bindings.push(Binding {
            target,
            channel,
            live: false,
            weight: 0.0,
            extra_weight: 0.0,
            value: Vec4::W,
            extra: Vec4::ZERO,
            original: Vec4::W,
            previous: Vec4::W,
            changed: 0,
        });
        self.bindings.len() as u32 - 1
    }
    /// `original`: animasyondan önceki değer; bağ açılırken kaydedilir.
    pub fn set_live(&mut self, binding: u32, original: Option<Vec4>) {
        let b = &mut self.bindings[binding as usize];
        b.live = original.is_some();
        if let Some(v) = original {
            (b.original, b.value) = (v, v);
        }
    }
    /// `bindings`: klip kanalı başına bağ sırası; `u32::MAX` o kanalı atlar. Panik: uzunluk tutmuyorsa.
    pub fn add_action(&mut self, clip: Arc<Clip>, bindings: Vec<u32>) -> ActionId {
        assert_eq!(clip.channels.len(), bindings.len(), "number of channels");
        let action = Some(Action {
            cursors: vec![0; clip.groups.len()],
            clip,
            bindings,
        });
        let free = self.actions.iter().position(Option::is_none);
        let id = free.unwrap_or(self.actions.len());
        if free.is_some() {
            self.actions[id] = action;
        } else {
            self.actions.push(action);
        }
        ActionId(id as u32)
    }
    /// Numara sonraki `add_action`'a verilebilir.
    pub fn remove_action(&mut self, id: ActionId) {
        self.actions[id.0 as usize] = None;
    }

    /// Bütün açık bağların yeni değerini hesaplar. Silinmiş eylem atlanır.
    pub fn evaluate(&mut self, layers: &[Layer]) {
        self.epoch += 1;
        let bindings = &mut self.bindings;
        for b in bindings.iter_mut() {
            (b.weight, b.extra_weight, b.previous) = (0.0, 0.0, b.value);
        }
        for layer in layers {
            let (id, time) = match layer.source {
                Source::Clip(id, time) if !time.is_nan() => (id, time),
                Source::Clip(..) => continue,
                Source::Value(index, v) => {
                    if let Some(b) = bindings.get_mut(index as usize) {
                        b.mix(v, b.channel == Channel::Rotation, layer);
                    }
                    continue;
                }
            };
            let Some(Some(action)) = self.actions.get_mut(id.0 as usize) else {
                continue;
            };
            let clip = &action.clip;
            for (g, cursor) in clip.groups.iter().zip(&mut action.cursors) {
                let map = &action.bindings;
                g.sample(cursor, time, |column, rotation, v| {
                    let index = map[g.tracks[column] as usize];
                    if index != NONE {
                        bindings[index as usize].mix(v, rotation, layer);
                    }
                });
            }
        }
        for b in bindings.iter_mut().filter(|b| b.live) {
            b.finish();
            if b.value != b.previous {
                b.changed = self.epoch;
            }
        }
    }
    /// Yapılan `evaluate` sayısı.
    pub fn epoch(&self) -> u32 {
        self.epoch
    }
    /// Bağın değeri `since` numaralı hesaptan sonra değişti mi?
    pub fn changed(&self, binding: u32, since: u32) -> bool {
        let b = &self.bindings[binding as usize];
        b.live && b.changed > since
    }

    /// Son `evaluate`'in değeri; konum ve ölçekte `w` anlamsızdır.
    pub fn value(&self, binding: u32) -> Vec4 {
        self.bindings[binding as usize].value
    }

    /// `since` numaralı hesaptan sonra değişen değerleri sahneye yazar; `node`: hedefin düğümü. Duran animasyon,
    /// three.js'teki gibi, elle yazılmış değeri ezmez.
    pub fn apply(&self, scene: &mut Scene, since: u32, node: impl Fn(u32) -> Option<NodeId>) {
        for b in self.bindings.iter().filter(|b| b.live && b.changed > since) {
            if let Some(id) = node(b.target) {
                let v = b.value;
                match b.channel {
                    Channel::Position => scene.transform_mut(id).position = v.xyz(),
                    Channel::Rotation => scene.transform_mut(id).rotation = Quat::from_vec4(v),
                    Channel::Scale => scene.transform_mut(id).scale = v.xyz(),
                    Channel::Weights(k) => scene
                        .set_morph_weights(id, k as usize * 4, &v.to_array())
                        .expect("invalid node"),
                }
            }
        }
    }
}

impl Binding {
    fn blend(a: Vec4, b: Vec4, t: f32, rotation: bool) -> Vec4 {
        if rotation {
            slerp(a, b, t)
        } else {
            a * (1.0 - t) + b * t
        }
    }
    /// three.js `PropertyMixer.accumulate` ve `accumulateAdditive`.
    #[inline]
    fn mix(&mut self, v: Vec4, rotation: bool, layer: &Layer) {
        if layer.additive {
            if self.extra_weight == 0.0 {
                self.extra = if rotation { Vec4::W } else { Vec4::ZERO };
            }
            self.extra = if rotation {
                slerp(self.extra, multiply(self.extra, v), layer.weight)
            } else {
                self.extra + v * layer.weight
            };
            self.extra_weight += layer.weight;
        } else if self.weight == 0.0 {
            (self.value, self.weight) = (v, layer.weight);
        } else {
            self.weight += layer.weight;
            self.value = Self::blend(self.value, v, layer.weight / self.weight, rotation);
        }
    }
    /// `PropertyMixer.apply`: eksik ağırlığı özgün değerle tamamlar, sonra ekleri uygular.
    fn finish(&mut self) {
        let rotation = self.channel == Channel::Rotation;
        if self.weight == 0.0 {
            self.value = self.original;
        } else if self.weight < 1.0 {
            self.value = Self::blend(self.value, self.original, 1.0 - self.weight, rotation);
        }
        if self.extra_weight > 0.0 {
            self.value = if rotation {
                multiply(self.value, self.extra)
            } else {
                self.value + self.extra
            };
        }
    }
}

/// Düğümün şimdiki değeri; `Mixer::set_live`'ın `original`'ı. Panik: geçersiz tutamaç.
pub fn current(scene: &Scene, id: NodeId, channel: Channel) -> Vec4 {
    let t = scene.transform(id);
    match channel {
        Channel::Position => t.position.extend(0.0),
        Channel::Rotation => t.rotation.into(),
        Channel::Scale => t.scale.extend(0.0),
        Channel::Weights(k) => {
            let w = scene.morph_weights(id);
            Vec4::from_array(std::array::from_fn(|i| {
                w.get(k as usize * 4 + i).copied().unwrap_or(0.0)
            }))
        }
    }
}

#[cfg(test)]
mod tests;
