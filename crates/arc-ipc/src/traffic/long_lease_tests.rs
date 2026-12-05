//! The long-lease route and the exact projections for readers that did not negotiate it.
use super::*;
use crate::{
    governor::{self, GovernorJobRequest},
    jobs::{JobId, ProcessIdentity},
    traffic::{self, catalogue, diagnostics, native},
    JobClass, Locality, Reason, Request, Response, Uncertainty,
};
use serde_json::{json, Value};

fn long_leases() -> Vec<Classification> {
    arc_detector::long_lease::VOCABULARY
        .iter()
        .map(|(reason, class)| Classification {
            classification: *class,
            locality: Locality::HostLocal,
            reason: *reason,
            uncertainty: Uncertainty::None,
        })
        .collect()
}

fn enqueue(classification: Classification) -> Value {
    json!(GovernorJobRequest::Traffic {
        request: JobRequest::Enqueue {
            job_id: JobId::try_from("a".repeat(32)).unwrap(),
            observer: ProcessIdentity::capture(std::process::id()).unwrap(),
            classification,
            lineage_context: None,
            project: None,
            event: None,
            usage: None,
            scheduling: None,
        }
    })
}

const UNKNOWN: Classification = Classification {
    classification: JobClass::Unknown,
    locality: Locality::Unknown,
    reason: Reason::UnresolvedCommand,
    uncertainty: Uncertainty::Observe,
};

#[test]
fn only_the_long_lease_operation_admits_dev_server_and_watch_records() {
    let records = long_leases();
    assert_eq!(records.len(), 6);
    for classification in records {
        assert!(classification.is_consistent(), "{classification:?}");
        let payload = enqueue(classification);
        assert!(decode_job(OPERATION_JOB, &payload).is_ok());
        assert_eq!(
            catalogue::decode_job(catalogue::OPERATION_JOB, &payload),
            Err(ERROR_INVALID_REQUEST)
        );
        assert_eq!(
            native::decode_job(native::OPERATION_JOB, &payload),
            Err(ERROR_INVALID_REQUEST)
        );
        assert_eq!(governor::decode_job(&payload), Err(ERROR_INVALID_REQUEST));
        for operation in [traffic::OPERATION_TRAFFIC_JOB, traffic::OPERATION_BUN_JOB] {
            assert_eq!(
                traffic::decode_job_for(operation, &payload["request"]),
                Err(ERROR_INVALID_REQUEST)
            );
        }
        assert_eq!(
            decode_job(catalogue::OPERATION_JOB, &payload),
            Err(ERROR_UNSUPPORTED_CAPABILITY)
        );
    }
    for existing in arc_detector::native::CLASSIFICATIONS {
        assert_eq!(
            decode_job(OPERATION_JOB, &enqueue(existing)),
            Err(ERROR_INVALID_REQUEST)
        );
    }
    assert_eq!(
        traffic::Capabilities::long_lease_supported().capability,
        CAPABILITY
    );
    let request = Request::new("long-lease-probe", OPERATION_CAPABILITIES);
    let response = Response::ok(&request.request_id, json!({ "capability": CAPABILITY }));
    assert_eq!(
        traffic::interpret_probe_for(&request, &response, OPERATION_CAPABILITIES, CAPABILITY),
        traffic::ProbeResult::Supported
    );
    assert_eq!(
        traffic::interpret_probe_for(
            &request,
            &response,
            OPERATION_CAPABILITIES,
            catalogue::CAPABILITY
        ),
        traffic::ProbeResult::Invalid
    );
}

fn admitted(classification: Classification) -> diagnostics::DiagnosticResult {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../apps/desktop/tests/fixtures/traffic-scripts-wire.json"
    ))
    .unwrap();
    let mut result = fixture["results"][3].clone();
    result["classification"] = json!(classification);
    serde_json::from_value(result).unwrap()
}

#[test]
fn protocol_1_snapshots_and_pre_long_lease_readers_receive_unknown_never_build() {
    for classification in long_leases() {
        assert_eq!(classification.legacy(), UNKNOWN);
        let shown = project_diagnostic(admitted(classification));
        assert_eq!(shown.classification, Some(UNKNOWN));
        assert_eq!(shown.admission, None);
        let payload = json!(shown);
        assert!(diagnostics::decode_result(&payload, &shown.job_id).is_ok());
        let text = payload.to_string();
        for hidden in ["DEV_SERVER", "WATCH", "BUILD"] {
            assert!(!text.contains(hidden), "{text}");
        }
    }
    for existing in arc_detector::native::CLASSIFICATIONS {
        assert_eq!(project_diagnostic(admitted(existing)), admitted(existing));
    }
}
