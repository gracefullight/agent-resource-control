//! Switch-catalogue contract (wave 1) against a real resident daemon,
//! through the registered Tauri commands only (MockRuntime IPC, production
//! `DesktopBridge`; contract `.arc-verify/switch-catalogue/contract.md`).
//!
//! Seam: `policy_switch_get` serves every catalogue key at its SRS 15.5
//! default (ON, revision 0); `policy_switch_set` is a receipt-less
//! compare-and-set on a catalogue key (`notifications.cleanup`, with no
//! pre-commit effect) whose stale revision is refused; and the registered
//! `sweep_cleanup_summary` and `meter_measurement` commands carry the
//! daemon's typed replies, including a stored summary's counts and bytes.
//! `startup.*` is never set here: switch-catalogue Lane B adds launchctl to
//! that route.
use super::sweep_daemon::{call, SweepDaemon};
use super::*;
use arc_ipc::{
    governor::{GovernorMutationResult, GovernorSwitchKey, GovernorSwitchReadResult},
    meter::measurement::MeterMeasurement,
    sweep::{
        cleanup_summary::{BytesBasis, CleanupSummaries},
        SweepKind,
    },
};

#[test]
fn switch_catalogue_keys_and_reads_are_registered_and_typed() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let app = App::new(daemon.bridge());

    for key in GovernorSwitchKey::CATALOGUE {
        let read: GovernorSwitchReadResult =
            call(&app, "policy_switch_get", json!({ "key": key.as_str() }));
        assert_eq!(
            (read.switch.key, read.switch.enabled, read.switch.revision),
            (key, true, 0),
            "{key:?}"
        );
    }

    let set = |enabled: bool, revision: u64| -> GovernorMutationResult {
        call(
            &app,
            "policy_switch_set",
            json!({"request": {
                "key": "notifications.cleanup",
                "enabled": enabled,
                "expected_revision": revision,
                "mutation_id": format!("{revision}-{:032x}", 7),
            }}),
        )
    };
    assert!(matches!(
        set(false, 0),
        GovernorMutationResult::Committed { changed: true, ref switch, .. }
            if switch.revision == 1 && !switch.enabled
    ));
    assert!(matches!(
        set(true, 0),
        GovernorMutationResult::Conflict { ref switch, .. } if switch.revision == 1
    ));

    let summary: CleanupSummaries = call(&app, "sweep_cleanup_summary", json!({}));
    assert!(summary.is_valid());
    assert!(!summary.enabled, "the committed OFF is reported");

    // A stored summary crosses the registered bridge command unchanged:
    // per-kind counts in SweepKind order and the labelled-estimate bytes.
    rusqlite::Connection::open(&daemon.fixture.database)
        .unwrap()
        .execute(
            "INSERT INTO cleanup_summaries(dedup_key,recorded_at_ms,counts_json,
               reclaimed_bytes,bytes_basis)
             VALUES('bridge-pass',1700000000000,'{\"cache\":1,\"browser\":2}',4096,'estimate')",
            [],
        )
        .unwrap();
    let summary: CleanupSummaries = call(&app, "sweep_cleanup_summary", json!({}));
    assert!(summary.is_valid());
    let [stored] = summary.summaries.as_slice() else {
        panic!("one stored summary: {summary:?}");
    };
    assert_eq!(
        stored
            .counts
            .iter()
            .map(|count| (count.kind, count.deleted))
            .collect::<Vec<_>>(),
        [(SweepKind::Browser, 2), (SweepKind::Cache, 1)]
    );
    assert_eq!(
        (
            stored.recorded_at_ms,
            stored.reclaimed_bytes,
            stored.bytes_basis
        ),
        (1_700_000_000_000, 4096, BytesBasis::Estimate)
    );

    let measurement: MeterMeasurement = call(&app, "meter_measurement", json!({}));
    assert!(measurement.is_valid());
    assert!(measurement.enabled && measurement.paused_since_ms.is_none());
}
