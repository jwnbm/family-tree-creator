//! Viewport-cullable world-space canvas projection. Screen rendering lives separately.
pub mod scene;
pub(in crate::presentation) mod bindings;
mod rendering;
mod spatial_index;
pub mod view_model;
pub mod viewport;

pub use scene::SceneBuilder;
pub use view_model::{EdgeVm, EventVm, GroupVm, PersonNodeVm, SceneDetail, VisibleScene};
pub use viewport::Viewport;
