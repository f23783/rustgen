//! ucgen-core: GPU'dan bağımsız sahne. Bütün veri GPU'ya kopyalanacağı düzende tutulur.
pub mod camera;
pub mod geometry;
pub mod material;
pub mod scene;
pub use camera::{Frustum, PerspectiveCamera};
pub use geometry::{Geometry, Vertex};
pub use glam;
pub use material::{Material, Shading, Side};
pub use scene::*;
