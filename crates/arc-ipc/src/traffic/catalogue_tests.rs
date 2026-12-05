//! The v2 route and the exact projections for readers that did not negotiate it.
use super::*;
use crate::{
    governor::{self, GovernorJobRequest},
    jobs::{JobId, ProcessIdentity},
    traffic::{self, diagnostics, native},
    Classification, JobClass, Locality, Reason, Request, Response, Uncertainty,
};
use serde_json::{json, Value};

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

#[test]
fn only_v2_admits_catalogue_vocabulary_and_v1_is_not_widened() {
    for classification in arc_detector::catalogue::vocabulary::classifications() {
        let payload = enqueue(classification);
        assert!(
            decode_job(OPERATION_JOB, &payload).is_ok(),
            "{classification:?}"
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
            decode_job(native::OPERATION_JOB, &payload),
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
        traffic::Capabilities::catalogue_supported().capability,
        CAPABILITY
    );
    for (operation, capability) in [
        (OPERATION_CAPABILITIES, CAPABILITY),
        (OPERATION_DIAGNOSTICS_CAPABILITIES, DIAGNOSTICS_CAPABILITY),
    ] {
        let request = Request::new("catalogue-probe", operation);
        let response = Response::ok(&request.request_id, json!({ "capability": capability }));
        assert_eq!(
            traffic::interpret_probe_for(&request, &response, operation, capability),
            traffic::ProbeResult::Supported
        );
        // A v1 peer's answer never stands for v2.
        assert_eq!(
            traffic::interpret_probe_for(&request, &response, operation, native::CAPABILITY),
            traffic::ProbeResult::Invalid
        );
    }
}

/// A completed, released admission as the desktop wire fixture records it.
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
fn pre_v2_and_protocol_1_readers_receive_existing_vocabulary_only() {
    for classification in arc_detector::catalogue::vocabulary::classifications() {
        let stored = admitted(classification);
        assert!(stored.is_valid() && stored.admission.is_some());
        let shown = Classification {
            classification: classification.classification,
            locality: Locality::HostLocal,
            reason: Reason::CompoundLocal,
            uncertainty: Uncertainty::None,
        };
        // Native v1, Python and Bun-script diagnostics readers (the desktop
        // reads the first it negotiates): class, locality and admission kept.
        for projected in [
            stored.clone().before_catalogue(),
            stored.clone().before_native(),
            stored.clone().legacy(),
        ] {
            assert_eq!(projected.classification, Some(shown), "{classification:?}");
            assert_eq!(projected.admission, stored.admission);
            let payload = json!(projected);
            assert!(diagnostics::decode_result(&payload, &stored.job_id).is_ok());
            let text = payload.to_string();
            assert!(
                !text.contains(&json!(classification.reason).to_string()),
                "{text}"
            );
        }
        // The v2 reader receives the stored record unchanged.
        assert_eq!(stored.classification, Some(classification));
        // Protocol-1 job snapshots and v1 admission fallbacks: UNKNOWN.
        assert_eq!(
            classification.legacy(),
            Classification {
                classification: JobClass::Unknown,
                locality: Locality::Unknown,
                reason: Reason::UnresolvedCommand,
                uncertainty: Uncertainty::Observe,
            }
        );
    }
    // Existing records are untouched by the catalogue projection.
    for existing in arc_detector::native::CLASSIFICATIONS {
        assert_eq!(admitted(existing).before_catalogue(), admitted(existing));
    }
}
