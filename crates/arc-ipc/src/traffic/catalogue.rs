//! The detector-catalogue extension `traffic.native-tools.v2` (DET-003,
//! DET-010, DET-013). Same Governor execution, launch/ACK and diagnostic
//! envelopes and authentication as `traffic.native-tools.v1`, which is not
//! widened: its peers never receive a catalogue reason. A v2 job carries only
//! a reason declared in `arc_detector::catalogue::vocabulary`. A reader that
//! did not negotiate the v2 diagnostics capability receives
//! `Classification::catalogue_projection` (same class and HOST_LOCAL, reason
//! COMPOUND_LOCAL); a protocol-1 peer receives `Classification::legacy`
//! (UNKNOWN/UNRESOLVED_COMMAND/OBSERVE). Constants and decoding alone never
//! advertise or enable a daemon route.
use crate::{traffic::JobRequest, ERROR_INVALID_REQUEST, ERROR_UNSUPPORTED_CAPABILITY};

pub use super::native::{
    NativeJobRequest as CatalogueJobRequest, NativeJobResult as CatalogueJobResult,
};

pub const CAPABILITY: &str = "traffic.native-tools.v2";
pub const OPERATION_CAPABILITIES: &str = "traffic.native-tools.v2.capabilities";
pub const OPERATION_JOB: &str = "traffic.native-tools.v2.job";
pub const DIAGNOSTICS_CAPABILITY: &str = "traffic.native-tools.diagnostics.v2";
pub const OPERATION_DIAGNOSTICS_CAPABILITIES: &str =
    "traffic.native-tools.diagnostics.v2.capabilities";
pub const OPERATION_DIAGNOSTICS_JOB: &str = "traffic.native-tools.diagnostics.v2.job";

impl super::Capabilities {
    pub fn catalogue_supported() -> Self {
        Self {
            capability: CAPABILITY.to_owned(),
        }
    }
}

/// Decode a v2 job; an enqueue must carry a catalogue classification.
pub fn decode_job(
    operation: &str,
    payload: &serde_json::Value,
) -> Result<CatalogueJobRequest, &'static str> {
    // Reject unsupported operations before decoding any additive vocabulary.
    if operation != OPERATION_JOB {
        return Err(ERROR_UNSUPPORTED_CAPABILITY);
    }
    let request: CatalogueJobRequest =
        crate::policy::decode(payload, crate::governor::MAX_EXECUTION_BYTES)?;
    let allowed = match &request {
        CatalogueJobRequest::Traffic {
            request: JobRequest::Enqueue { classification, .. },
        } => classification.is_catalogue_tool(),
        _ => true,
    };
    (allowed && request.is_valid())
        .then_some(request)
        .ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
#[path = "catalogue_tests.rs"]
mod tests;
