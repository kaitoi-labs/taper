//! Independent parametric modeling core. All front ends share the same evaluator.
mod cast;
pub mod design;
mod draft;
pub mod eval;
pub mod fit;
pub mod frame;
pub mod language;
mod material;
#[cfg(feature = "mechanism")]
pub mod mechanism;
pub mod mesh;
mod outline;
pub mod output;
mod preview;
mod producer;
pub mod report;
pub mod revision;
pub mod step;
pub mod store;
pub mod sweep;
pub mod turn;

pub type Result<T> = std::result::Result<T, String>;
// Each guest exports just its own interface. Unused writers can be stripped.
#[cfg(all(target_arch = "wasm32", not(feature = "mechanism")))]
mod wasm;
