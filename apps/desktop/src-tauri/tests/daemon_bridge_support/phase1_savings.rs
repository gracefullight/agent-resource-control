//! The savings lane extends this registered real-daemon router test module.
use super::{daemon_bridge_support::RealDaemon, meter_router::Router, serialization};
use serde_json::json;

#[test]
fn seam_savings_real_daemon_registered_router_health() {
    let _serial = serialization::serial();
    let mut case = RealDaemon::isolated("phase1-savings-seam");
    let router = Router::new(case.bridge.clone());
    let health = router.call("daemon_health", json!({})).unwrap();
    assert_eq!(health["data"]["daemon"], "running");
    assert_eq!(health["data"]["protocol_version"], 1);
    case.stop("phase1-savings-seam");
}

#[test]
fn savings_registered_router_reads_real_daemon_and_missing_baseline() {
    let _serial = serialization::serial();
    let mut case = RealDaemon::isolated("phase1-savings-registered-read");
    let router = Router::new(case.bridge.clone());
    let reply = router.call("meter_savings", json!({})).unwrap();
    let report = &reply["data"];
    assert_eq!(report["estimate"]["availability"], "unavailable");
    assert_eq!(report["estimate"]["reason"], "missing_baseline");
    assert_eq!(report["reclaimed_availability"], "unavailable");
    assert!(report["reclaimed_bytes"].is_null());
    assert!(arc_ipc::meter::savings::decode_report(report).is_ok());
    case.stop("phase1-savings-registered-read");
}
