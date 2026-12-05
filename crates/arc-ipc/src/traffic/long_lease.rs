//! The long-lease extension `traffic.long-lease.v1` (TRF-019; SRS §8.1
//! L649-650, §9.11 L991). Same Governor execution, launch/ACK and diagnostic
//! envelopes and authentication as `traffic.native-tools.v1`. A long-lease
//! job carries only a DEV_SERVER or WATCH record declared in
//! `arc_detector::long_lease::VOCABULARY`; no earlier operation is widened.
//!
//! Exact projections for every reader that did not negotiate long leases:
//! - protocol-1 peers, job snapshots and v1 admission fallbacks receive
//!   `Classification::legacy` = UNKNOWN/UNKNOWN/UNRESOLVED_COMMAND/OBSERVE;
//! - diagnostics readers other than `OPERATION_DIAGNOSTICS_JOB` (Bun
//!   script, Python, native v1 and v2 — the desktop's readers) receive
//!   [`project_diagnostic`]: the same UNKNOWN record and no admission,
//!   because UNKNOWN cannot establish a reservation. Never BUILD.
//!
//! Constants and decoding alone never advertise or enable a daemon route.
use crate::{
    traffic::{diagnostics::DiagnosticResult, JobRequest},
    Classification, ERROR_INVALID_REQUEST, ERROR_UNSUPPORTED_CAPABILITY,
};

pub use arc_detector::long_lease::VOCABULARY;

pub use super::native::{
    NativeJobRequest as LongLeaseJobRequest, NativeJobResult as LongLeaseJobResult,
};

pub const CAPABILITY: &str = "traffic.long-lease.v1";
pub const OPERATION_CAPABILITIES: &str = "traffic.long-lease.v1.capabilities";
pub const OPERATION_JOB: &str = "traffic.long-lease.v1.job";
/// Served by every daemon that answers `OPERATION_CAPABILITIES` with
/// `CAPABILITY`; the one diagnostics read that returns a stored long-lease
/// record and its admission unchanged.
pub const OPERATION_DIAGNOSTICS_JOB: &str = "traffic.long-lease.v1.diagnostics.job";

impl super::Capabilities {
    pub fn long_lease_supported() -> Self {
        Self {
            capability: CAPABILITY.to_owned(),
        }
    }
}

/// A DEV_SERVER or WATCH record.
pub fn is_long_lease(classification: &Classification) -> bool {
    arc_detector::long_lease::is_long_lease(classification)
}

/// Decode a long-lease job; an enqueue must carry a long-lease record.
pub fn decode_job(
    operation: &str,
    payload: &serde_json::Value,
) -> Result<LongLeaseJobRequest, &'static str> {
    // Reject unsupported operations before decoding any additive vocabulary.
    if operation != OPERATION_JOB {
        return Err(ERROR_UNSUPPORTED_CAPABILITY);
    }
    let request: LongLeaseJobRequest =
        crate::policy::decode(payload, crate::governor::MAX_EXECUTION_BYTES)?;
    let allowed = match &request {
        LongLeaseJobRequest::Traffic {
            request: JobRequest::Enqueue { classification, .. },
        } => is_long_lease(classification),
        _ => true,
    };
    (allowed && request.is_valid())
        .then_some(request)
        .ok_or(ERROR_INVALID_REQUEST)
}

/// The reply copy for every diagnostics operation except
/// `OPERATION_DIAGNOSTICS_JOB`. Other records are returned unchanged.
pub fn project_diagnostic(mut result: DiagnosticResult) -> DiagnosticResult {
    if result.classification.as_ref().is_some_and(is_long_lease) {
        result.classification = result.classification.map(Classification::legacy);
        result.admission = None;
    }
    result
}

#[cfg(test)]
#[path = "long_lease_tests.rs"]
mod tests;
