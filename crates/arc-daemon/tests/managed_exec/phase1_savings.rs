//! Existing recorded elapsed/outcome schema seam for the savings lane.
#[test]
fn seam_savings_uses_recorded_elapsed_and_outcome() {
    use arc_ipc::meter::{decode_report, RunClock, TerminalOutcome};

    let value = serde_json::from_str(include_str!(
        "../../../arc-core/tests/fixtures/job-meter-report.json"
    ))
    .unwrap();
    let report = decode_report(&value).expect("existing recorded report");
    assert_eq!(report.run_elapsed.clock, RunClock::Monotonic);
    assert_eq!(report.run_elapsed.seconds, Some(3.0));
    assert_eq!(report.outcome, TerminalOutcome::Exited { code: 0 });
}

// The savings lane's assigned test lives under usage_summary. The contract
// pre-registers this managed_exec seam; integration may register it directly.
mod usage_summary {
    mod phase1_savings {
        include!("../usage_summary/phase1_savings.rs");
    }
}
