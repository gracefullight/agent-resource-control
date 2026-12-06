//! Phase 4 self-tuning seam (contract, wave 1). Pure types and rules only:
//! storage, the switches and the daemon hooks live in `arc_storage::learning`
//! and `arc-daemon`. No LLM, GPU, Python service or model runtime (SRS 11.2,
//! ADR-010): Rust arithmetic over SQLite aggregates on this host.
pub mod adaptive;
pub mod backfill;
pub mod cost_model;
pub mod explore;
pub mod foreground;
mod gate;
pub mod host_profile;
pub mod power;
mod reason;
pub mod rebuild_cost;
mod signature;
mod tuning;

pub use gate::LearningGate;
pub use reason::{
    l0_window_bound, EstimateBasis, FallbackReason, HostProfile, LearnedEvidence, LearningReason,
    Proposal, LEARNING_POLICY_VERSION, MAX_EVIDENCE_BYTES,
};
pub use signature::{class_tag, host_os_arch, ToolFamily, WorkloadSignature};
pub use tuning::{PolicyTuning, MAX_TUNING_BYTES, TUNING_FILE_ENV};
