//! Types for the separately negotiated scheduling extension.
use arc_detector::admission_facts::valid_claims;
pub use arc_detector::admission_facts::{
    JobFingerprint, ResourceClaim, ResourceKind, SourceTreeIdentity,
};
use serde::{Deserialize, Serialize};

pub const CAPABILITY: &str = "traffic.scheduling.v1";
pub const ADVERTISEMENT: &str = ".traffic-scheduling-v1";

/// A successful controlling-terminal process-group comparison is required
/// before reporting either verified value. Absence or failure is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForegroundSignal {
    Foreground,
    Background,
    Unknown,
}

/// Wire carrier for `JobRequest::Enqueue.scheduling`. A client sends it only
/// after the peer advertises `CAPABILITY`; an absent carrier means the request
/// keeps protocol-1 ordering, exactly like `Unknown`.
///
/// Phase 4 traffic polish (contract
/// `.arc-verify/phase-4-traffic-polish/contract.md`): the job fingerprint
/// (TRF-020/TRF-021) and the exclusive-resource claims (TRF-017) ride on
/// the same carrier and are omitted when absent, so a carrier without them
/// keeps its earlier bytes. An absent fingerprint is never coalesced or
/// superseded; no claim never waits for a resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchedulingFields {
    pub foreground: ForegroundSignal,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<Box<JobFingerprint>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<ResourceClaim>,
}

impl SchedulingFields {
    /// The carrier of a request that sends only the foreground signal.
    pub fn foreground(foreground: ForegroundSignal) -> Self {
        Self {
            foreground,
            fingerprint: None,
            claims: Vec::new(),
        }
    }
    pub fn is_valid(&self) -> bool {
        self.fingerprint
            .as_deref()
            .is_none_or(JobFingerprint::is_valid)
            && valid_claims(&self.claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::{JobId, ProcessIdentity};
    use crate::traffic::JobRequest;
    use serde_json::{json, Value};

    fn enqueue(scheduling: Option<SchedulingFields>) -> JobRequest {
        JobRequest::Enqueue {
            job_id: JobId::try_from("a".repeat(32)).unwrap(),
            observer: ProcessIdentity::capture(std::process::id()).unwrap(),
            classification: serde_json::from_value(json!({"classification":"BUILD",
                "locality":"HOST_LOCAL","reason":"CARGO_BUILD","uncertainty":"NONE"}))
            .unwrap(),
            lineage_context: None,
            project: None,
            event: None,
            usage: None,
            scheduling,
        }
    }

    #[test]
    fn absent_carrier_keeps_protocol_one_bytes_and_present_carrier_round_trips() {
        let legacy = serde_json::to_value(enqueue(None)).unwrap();
        assert!(legacy.get("scheduling").is_none());
        for foreground in [
            ForegroundSignal::Foreground,
            ForegroundSignal::Background,
            ForegroundSignal::Unknown,
        ] {
            let request = enqueue(Some(SchedulingFields::foreground(foreground)));
            let wire = serde_json::to_value(&request).unwrap();
            assert_eq!(wire["scheduling"], json!({ "foreground": foreground }));
            assert_eq!(serde_json::from_value::<JobRequest>(wire).unwrap(), request);
        }
        let mut extra = legacy.clone();
        extra["scheduling"] = json!({"foreground":"foreground","pgid":1});
        assert!(serde_json::from_value::<JobRequest>(extra).is_err());
        let mut unknown = legacy;
        unknown["scheduling"] = Value::String("foreground".into());
        assert!(serde_json::from_value::<JobRequest>(unknown).is_err());
    }
}
