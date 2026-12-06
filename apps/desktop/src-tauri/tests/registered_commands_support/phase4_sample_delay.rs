//! Phase 4 closeout (contract wave 1; Lane C owns this file in wave 2):
//! NFR-006 item 2, the delay from a received Meter sample to the UI, through
//! the registered `meter_snapshot` command against a real resident daemon
//! (MockRuntime IPC, production `DesktopBridge`). No new Tauri command or IPC
//! operation: the reply is `Received { data, received_at_ms }` and the
//! sample's monotonic delay to the bridge is `MeterSnapshot.age_ms`.
//!
//! Seam: this module is mounted by `registered_commands.rs`; Lane C adds the
//! test that records a finite sample-to-bridge delay.
use super::sweep_daemon::{wait_for, SweepDaemon};
use super::*;

fn wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// NFR-006 item 2: the registered `meter_snapshot` against a real daemon
/// carries the bridge's receipt time and the sample's delay to the bridge.
/// `received_at_ms` is a finite wall-clock instant taken by the bridge
/// between the invoke and its return; `age_ms` is a finite, non-negative
/// monotonic delay no older than the daemon itself (a causality bound, not
/// a latency limit). The measured delay is printed, never asserted against
/// a speed.
#[test]
fn nfr_006_registered_meter_snapshot_records_a_finite_sample_to_bridge_delay() {
    let _serial = coordination::serial();
    let started = std::time::Instant::now();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());
    let (reply, before, after) = wait_for("a Meter sample through the bridge", || {
        let before = wall_ms();
        let reply = app.invoke("meter_snapshot", json!({})).ok()?;
        Some((reply, before, wall_ms()))
    });
    let daemon_lifetime_ms = started.elapsed().as_millis();
    let received = reply["received_at_ms"]
        .as_u64()
        .unwrap_or_else(|| panic!("no received_at_ms: {reply}"));
    assert!(
        (before..=after).contains(&received),
        "{before} <= {received} <= {after}"
    );
    let age = reply["data"]["age_ms"]
        .as_u64()
        .unwrap_or_else(|| panic!("age_ms is not a finite non-negative integer: {reply}"));
    let snapshot = arc_ipc::meter::decode_snapshot(&reply["data"]).unwrap();
    assert_eq!(snapshot.age_ms, age);
    assert!(
        u128::from(age) <= daemon_lifetime_ms,
        "a sample cannot be older than its daemon: {age} > {daemon_lifetime_ms}"
    );
    eprintln!("NFR-006 measured sample-to-bridge delay (age_ms): {age} ms");
}
