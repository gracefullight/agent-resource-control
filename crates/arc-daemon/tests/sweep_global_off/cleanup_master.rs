//! Switch-catalogue Lane C (`notifications.cleanup`, `governor.enabled`
//! master, §7.3 L624; contract `.arc-verify/switch-catalogue/contract.md`,
//! closing lists in `docs/requirements/closing.md` "§15.5 switch catalogue
//! and §7.3 Governor clauses").
//!
//! - [`master_kinds`]: with the Governor master switch committed OFF before
//!   a pass, every writable `sweeper.*` switch ON, scan-only OFF and an
//!   eligible fixture present, the browser, process, conversation, cache
//!   and container-artifact kinds start nothing destructive; ON lets the
//!   next pass delete (and record its summary).
//! - [`cleanup_summaries`]: the `notifications.cleanup` summary through the
//!   typed read and `arcctl`, OFF and scan-only (a phase of the shared-daemon
//!   test), and both switches turned OFF next to a running job (S4).
//!
//! Every case runs the production daemon and built `arcctl` on the arc-cli
//! sweep support modules (reused by path from the target root), with their
//! cleared environment, temporary HOME, explicit PATH and configuration,
//! LLVM_PROFILE_FILE forwarding, 60 s watchdogs and kill-on-drop fixtures.
//! Ages come from the sweep clock seam, never from waiting.
//!
//! Contract seam (existing behaviour only): the `sweep.cleanup_summary`
//! storage read serves the committed `notifications.cleanup` switch over
//! migration 0023's empty `cleanup_summaries` table, and committing the
//! Governor master OFF does not change that switch.
#[path = "cleanup_summaries.rs"]
mod cleanup_summaries;
#[path = "master_kinds.rs"]
mod master_kinds;

use super::{governor, TempDb};
use crate::sweep_daemon::SweepDaemon;
use arc_ipc::governor::{GovernorSwitchKey, SetGovernorSwitchRequest};
use serde_json::Value;
use std::time::Duration;

#[test]
fn switch_catalogue_seam_lane_c_cleanup_summary_read_follows_its_own_switch() {
    let mut db = TempDb::new();
    let connection = db.connection();
    let read = arc_storage::cleanup_summary::read(connection).unwrap();
    assert!(read.enabled && read.summaries.is_empty());

    let tx = connection.transaction().unwrap();
    let request = SetGovernorSwitchRequest {
        key: GovernorSwitchKey::CleanupNotifications,
        enabled: false,
        expected_revision: 0,
        mutation_id: format!("0-{}", "e".repeat(32)),
    };
    arc_storage::governor::set_switch(&tx, &request, 60).unwrap();
    tx.commit().unwrap();
    assert!(
        !arc_storage::cleanup_summary::read(connection)
            .unwrap()
            .enabled
    );

    governor(connection, false, 'f');
    let read = arc_storage::cleanup_summary::read(connection).unwrap();
    assert!(!read.enabled && read.summaries.is_empty());
}

/// `arcctl <args>` that must succeed.
fn ok(daemon: &SweepDaemon, args: &[&str]) -> String {
    let output = daemon.arcctl(args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    SweepDaemon::stdout(&output)
}

/// Commit one switch through built `arcctl`: it prints the daemon's
/// committed state and fails on a conflict or refusal.
fn set(daemon: &SweepDaemon, key: &str, on: bool) {
    let value = if on { "on" } else { "off" };
    let reply = ok(daemon, &["switch", "set", key, value]);
    assert!(
        reply.starts_with(&format!("{key} {value} · revision ")),
        "{reply}"
    );
}

/// Every writable `sweeper.*` switch ON and `sweeper.scan_only` OFF.
/// (`sweeper.project_roots` is derived from the registered folders.)
fn sweepers_on(daemon: &SweepDaemon) {
    let keys = GovernorSwitchKey::SWEEP.into_iter().filter(|key| {
        !matches!(
            key,
            GovernorSwitchKey::SweeperProjectRoots | GovernorSwitchKey::SweeperScanOnly
        )
    });
    let mut on = 0;
    for key in keys.map(GovernorSwitchKey::as_str) {
        if key.starts_with("sweeper.") {
            set(daemon, key, true);
            on += 1;
        }
    }
    assert_eq!(on, 12, "every sweeper kind switch");
    set(daemon, "sweeper.scan_only", false);
}

/// Commit the Governor master switch through `arcctl daemon pause|resume`
/// and read the committed switch back before any pass.
fn master(daemon: &SweepDaemon, on: bool) {
    daemon.json(&["daemon", if on { "resume" } else { "pause" }]);
    let read = daemon.json(&["daemon", "governor"]);
    assert_eq!(read["switch"]["key"], "governor.enabled", "{read}");
    assert_eq!(read["switch"]["enabled"], on, "{read}");
}

/// One integer read from the daemon's database, read-only.
fn count(daemon: &SweepDaemon, query: &str) -> i64 {
    let connection = rusqlite::Connection::open_with_flags(
        &daemon.fixture.database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    connection.busy_timeout(Duration::from_secs(10)).unwrap();
    connection.query_row(query, [], |row| row.get(0)).unwrap()
}

/// Destructive starts so far: every ledger row that entered DELETING wrote
/// one `gc.delete.started` row.
fn delete_starts(daemon: &SweepDaemon) -> i64 {
    count(
        daemon,
        "SELECT count(*) FROM audit_events WHERE event_type='gc.delete.started'",
    )
}

fn deleting_now(daemon: &SweepDaemon) -> i64 {
    count(
        daemon,
        "SELECT count(*) FROM gc_operations WHERE state='DELETING'",
    )
}

/// `arcctl sweep cleanup-summary --json`: the typed `sweep.cleanup_summary`
/// read, validated by the CLI.
fn summaries(daemon: &SweepDaemon) -> Value {
    let reply = daemon.json(&["sweep", "cleanup-summary"]);
    assert_eq!(reply["schema_version"], 1, "{reply}");
    reply
}

/// Exactly one summary more than `before`; the newest names only `kind`
/// (with `deleted` deletes when given, else at least one), reclaimed bytes
/// with the given basis.
fn assert_new_summary(
    daemon: &SweepDaemon,
    before: usize,
    kind: &str,
    deleted: Option<u64>,
    basis: &str,
) -> Value {
    let reply = summaries(daemon);
    let list = reply["summaries"].as_array().unwrap();
    assert_eq!(list.len(), before + 1, "{reply}");
    let newest = list[0].clone();
    let counts = newest["counts"].as_array().unwrap();
    assert_eq!(counts.len(), 1, "{reply}");
    assert_eq!(counts[0]["kind"], kind, "{reply}");
    let count = counts[0]["deleted"].as_u64().unwrap();
    assert!(count >= 1, "{reply}");
    if let Some(deleted) = deleted {
        assert_eq!(count, deleted, "{reply}");
    }
    assert_eq!(newest["bytes_basis"], basis, "{reply}");
    newest
}

fn summary_count(daemon: &SweepDaemon) -> usize {
    summaries(daemon)["summaries"].as_array().unwrap().len()
}

/// The committed-OFF pass of one kind: skipped by the master switch, with
/// no destructive start and no row left DELETING.
fn assert_held(daemon: &SweepDaemon, result: &Value, starts: i64) {
    assert_eq!(result["deleted"], 0, "{result}");
    assert_eq!(result["gate"], "governor off", "{result}");
    assert_eq!(delete_starts(daemon), starts, "a delete started while OFF");
    assert_eq!(deleting_now(daemon), 0);
}
