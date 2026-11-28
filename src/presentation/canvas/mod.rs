//! Viewport-cullable world-space canvas projection. Screen rendering lives separately.
pub(in crate::presentation) mod bindings;
pub mod interaction;
mod layers;
mod rendering;
pub mod scene;
mod spatial_index;
#[cfg(debug_assertions)]
pub mod telemetry;
mod tooltip;
pub mod view_model;
pub mod viewport;

pub use layers::LayerVisibility;
pub use scene::SceneBuilder;
pub use view_model::{EdgeVm, EventVm, GroupVm, PersonNodeVm, SceneDetail, VisibleScene};
pub use viewport::Viewport;
