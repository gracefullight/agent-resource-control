//! Pure memory-admission contracts. No native sampling, database or IPC owner.
//!
//! Task 1 supplies validated types; task 2 implements the evaluator and adapter.
mod decision;
pub mod evaluator;
mod fairness;
pub mod learning;
mod observation;
mod scripts;
pub mod traffic_gate;

pub use decision::*;
pub use fairness::{FairnessReason, NegotiatedReason};
pub use observation::*;
pub use scripts::ScriptPolicyLimits;
