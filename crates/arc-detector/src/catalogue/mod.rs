//! The detector catalogue: one registry slice per lane (DET-003, DET-010,
//! DET-013). Each lane owns its slice module and replaces its `ENTRIES`;
//! the core classifier, the registry and the vocabulary are not edited to
//! add a family. The lane order lives in [`crate::registry::LANES`].
pub mod build_graphs;
pub mod long_running;
pub mod native_tools;
pub mod scripts_python;
pub mod vocabulary;

pub use crate::registry::LANES;
