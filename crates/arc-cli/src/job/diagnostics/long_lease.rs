//! The exact DEV_SERVER or WATCH record of one job (TRF-019).
//!
//! Every earlier diagnostics read receives a long lease as the UNKNOWN /
//! UNRESOLVED_COMMAND projection with no admission
//! (`arc_ipc::traffic::long_lease::project_diagnostic`). When such a reply
//! arrives from a daemon answering `traffic.long-lease.v1.capabilities`,
//! the record is re-read once with `traffic.long-lease.v1.diagnostics.job` on
//! the same authenticated session and used only if it is a long lease whose
//! projection is exactly the first reply. Any failure, an older daemon or a
//! genuinely unresolved job keeps the first reply unchanged.
use crate::exec::transport::Failure;
use arc_ipc::{
    client::Session,
    jobs::JobId,
    traffic::{
        diagnostics::{decode_result, DiagnosticResult},
        long_lease, Capabilities,
    },
    Reason, Request,
};

pub(super) fn exact(
    probe: impl Fn(&'static str) -> Result<serde_json::Value, Failure>,
    session: &mut Session,
    payload: &serde_json::Value,
    job: &JobId,
    result: &DiagnosticResult,
) -> Option<DiagnosticResult> {
    if !result
        .classification
        .is_some_and(|c| c.reason == Reason::UnresolvedCommand)
    {
        return None;
    }
    let caps: Capabilities =
        serde_json::from_value(probe(long_lease::OPERATION_CAPABILITIES).ok()?).ok()?;
    if caps.capability != long_lease::CAPABILITY {
        return None;
    }
    let mut request = Request::new(crate::request_id(), long_lease::OPERATION_DIAGNOSTICS_JOB);
    request.payload = payload.clone();
    let read = decode_result(&session.exchange(&request, &|| false).ok()?, job).ok()?;
    let projected = long_lease::project_diagnostic(read.clone());
    (read
        .classification
        .as_ref()
        .is_some_and(long_lease::is_long_lease)
        && projected.classification == result.classification
        && result.admission.is_none())
    .then_some(read)
}
