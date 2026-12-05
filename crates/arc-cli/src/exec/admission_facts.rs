//! Phase 4 traffic-polish admission facts (contract, wave 1;
//! `.arc-verify/phase-4-traffic-polish/contract.md`). Integration owns this
//! file. `run.rs` collects the facts once, after classification and before
//! admission; `governor.rs` sends them in the negotiated
//! `traffic.scheduling.v1` carrier. Lane A supplies the fingerprint
//! (`fingerprint::collect`), Lane B the claims (`arc_detector::claims::extract`).
//! An invalid fingerprint or claim set is dropped here, so a lane defect can
//! never make the enqueue itself invalid: the job then runs exactly as
//! without facts.
use arc_ipc::traffic::scheduling::{
    ForegroundSignal, JobFingerprint, ResourceClaim, SchedulingFields,
};
use std::ffi::OsString;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct AdmissionFacts {
    pub fingerprint: Option<JobFingerprint>,
    pub claims: Vec<ResourceClaim>,
}

impl AdmissionFacts {
    /// The carrier for a daemon that advertises the scheduling extension.
    pub(super) fn scheduling(self, foreground: ForegroundSignal) -> SchedulingFields {
        let fields = SchedulingFields {
            foreground,
            fingerprint: self
                .fingerprint
                .filter(JobFingerprint::is_valid)
                .map(Box::new),
            claims: self.claims,
        };
        if fields.is_valid() {
            fields
        } else {
            SchedulingFields {
                claims: Vec::new(),
                ..fields
            }
        }
    }
}

/// The facts of this invocation, from its argv, this process's environment
/// (which the child inherits) and its classification.
pub(super) fn collect(
    argv: &[OsString],
    classification: &arc_detector::Classification,
) -> AdmissionFacts {
    let env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    AdmissionFacts {
        fingerprint: super::fingerprint::collect(argv, &env, classification),
        claims: arc_detector::claims::extract(argv, &env, classification),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::traffic::scheduling::ResourceKind;

    #[test]
    fn invalid_facts_are_dropped_and_absent_facts_keep_the_foreground_only_carrier() {
        let none = AdmissionFacts::default().scheduling(ForegroundSignal::Background);
        assert_eq!(
            none,
            SchedulingFields::foreground(ForegroundSignal::Background)
        );
        let bad = AdmissionFacts {
            fingerprint: Some(JobFingerprint {
                identity_digest: "x".into(),
                command_digest: "y".into(),
                source_tree: None,
                coalescible_io: true,
            }),
            claims: vec![ResourceClaim {
                kind: ResourceKind::TestDatabase,
                key: "postgres://user:secret@localhost/app".into(),
            }],
        };
        let carrier = bad.scheduling(ForegroundSignal::Unknown);
        assert_eq!(
            carrier,
            SchedulingFields::foreground(ForegroundSignal::Unknown)
        );
        assert!(carrier.is_valid());
    }
}
