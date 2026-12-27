use crate::NodeId;
use bytemuck::{Pod, Zeroable};
use glam::Affine3A;

/// Köşeyi etkileyen dört kemik. Ağırlıkların toplamı 1 olmalı.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct VertexSkin {
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SkinId(pub u32);

/// Silinmiş veya eksik kemiğin dünya matrisi birim matristir.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin {
    pub joints: Vec<Option<NodeId>>,
    pub inverse_bind: Vec<Affine3A>,
}
