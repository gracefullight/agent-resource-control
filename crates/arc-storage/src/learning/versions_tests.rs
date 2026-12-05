//! POL-012 item 2 storage rules: versions are recorded per learned step and
//! `policy.rollback` restores the previous learned version by
//! compare-and-set, inside the SRS 11.6 Safety Envelope. The daemon path is
//! `arc-cli/tests/policy_exploration`.
use super::*;
use crate::gc_ledger::tests::TempDb;
use arc_policy::learning::{FallbackReason, ToolFamily, WorkloadSignature};

fn signature() -> WorkloadSignature {
    WorkloadSignature {
        class: TrafficClass::Test,
        tool_family: ToolFamily::Gradle,
        project_key: None,
        os_arch: "macos-aarch64".into(),
    }
}

/// `samples` completed observed runs (default tuning: 5 give confidence 1).
fn observed(connection: &Connection, key: &str, samples: u8) {
    for n in 0..samples {
        let id = format!("{:032x}", u32::from(n) + 1);
        connection
            .execute(
                "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at,started_at,
                   finished_at,exit_code) VALUES(?1,'TEST','HOST_LOCAL','OBSERVE','SUCCEEDED',1,1,2,0)",
                [&id],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO policy_job_observations(job_id,signature_key,samples,max_overlap,
                   updated_at_ms) VALUES(?1,?2,1,1,1)",
                rusqlite::params![id, key],
            )
            .unwrap();
    }
}

/// Seed the signature's window row at `size` after a learned step (test
/// seeding of the step itself; `record` is the code under test).
fn step(connection: &Connection, size: u32, reason: &str, now: i64) -> Stored {
    let key = signature().key();
    connection
        .execute(
            "INSERT INTO policy_adaptive_windows(signature_key,job_class,window_size,l0_bound,version,
               policy_version,updated_at_ms) VALUES(?1,'TEST',1,4,1,'arc-l1-learning-v1',0)
             ON CONFLICT(signature_key) DO NOTHING",
            [&key],
        )
        .unwrap();
    connection
        .execute(
            "UPDATE policy_adaptive_windows SET previous_window=window_size,window_size=?2,
               version=version+1,last_reason=?3,last_change_at_ms=?4,updated_at_ms=?4
             WHERE signature_key=?1",
            rusqlite::params![key, size, reason, now],
        )
        .unwrap();
    adaptive_windows::load(connection, &key).unwrap().unwrap()
}

fn audits(connection: &Connection) -> Vec<serde_json::Value> {
    connection
        .prepare(
            "SELECT payload_redacted_json FROM audit_events WHERE event_type='policy.changed'
             ORDER BY rowid",
        )
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|p| serde_json::from_str(&p.unwrap()).unwrap())
        .collect()
}

fn active(connection: &Connection) -> Vec<(i64, i64, Option<i64>)> {
    connection
        .prepare("SELECT id,active,rolled_back_from FROM policy_versions ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The default `adaptive_interval_ms` (10 min): a rollback at least this
/// long after the window's last change may move it one step.
const REST: u64 = 600_000;

fn request(expected_version: u64) -> RollbackRequest {
    RollbackRequest { expected_version }
}

#[test]
fn each_learned_step_is_a_version_and_rollback_is_a_compare_and_set_to_the_parent() {
    let mut db = TempDb::new("policy-versions");
    let c = db.connection();
    let key = signature().key();
    observed(c, &key, 5);
    assert_eq!(current(c).unwrap(), 0);
    assert_eq!(
        rollback(c, &request(0), 9).unwrap(),
        RollbackResult::NoPreviousVersion { current_version: 0 }
    );
    let first = step(c, 2, "window_grown", 10);
    assert_eq!(record(c, &first, 10).unwrap(), (None, 1));
    let second = step(c, 3, "window_grown", 20);
    assert_eq!(record(c, &second, 20).unwrap(), (Some(1), 2));
    assert_eq!(current(c).unwrap(), 2);
    assert_eq!(active(c), [(1, 0, None), (2, 1, None)]);
    let state: String = c
        .query_row(
            "SELECT learned_state_json FROM policy_versions WHERE id=1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let state: serde_json::Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["window_size"], 2);

    // A stale expected version changes nothing.
    assert_eq!(
        rollback(c, &request(1), 30).unwrap(),
        RollbackResult::Conflict { current_version: 2 }
    );
    assert!(audits(c).is_empty());
    assert_eq!(adaptive_windows::load(c, &key).unwrap().unwrap().size, 3);

    let rolled = rollback(c, &request(2), 20 + REST).unwrap();
    assert_eq!(
        rolled,
        RollbackResult::RolledBack {
            from_version: 2,
            to_version: 1,
            policy_version: LEARNING_POLICY_VERSION.into(),
            rolled_back_at_ms: 20 + REST
        }
    );
    // The previous learned version (window 2), not L0 (window 1).
    let restored = adaptive_windows::load(c, &key).unwrap().unwrap();
    assert_eq!((restored.size, restored.previous_window), (2, Some(3)));
    assert_eq!(
        restored.last_change_at_ms,
        Some(20 + REST),
        "the rate limit restarts"
    );
    assert_eq!(active(c), [(1, 1, Some(2)), (2, 0, None)]);
    let rows = audits(c);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["reason"], "policy_rolled_back");
    let evidence = &rows[0]["evidence"];
    assert_eq!(
        (
            &evidence["window_before"],
            &evidence["window_after"],
            &evidence["policy_version_before"],
            &evidence["policy_version_after"],
            &evidence["sample_count"],
            &evidence["confidence_permille"]
        ),
        (
            &serde_json::json!(3),
            &serde_json::json!(2),
            &serde_json::json!(2),
            &serde_json::json!(1),
            &serde_json::json!(5),
            &serde_json::json!(1000)
        )
    );
    assert_eq!(
        rollback(c, &request(1), 30 + REST).unwrap(),
        RollbackResult::NoPreviousVersion { current_version: 1 }
    );
    assert_eq!(audits(c).len(), 1);
}

/// SRS 11.6: a rollback that would raise the window does not on low
/// confidence; it never undoes an anomaly fallback (L0 with its reason).
#[test]
fn a_rollback_never_raises_concurrency_on_low_confidence_or_out_of_an_anomaly() {
    let mut db = TempDb::new("policy-versions-envelope");
    let c = db.connection();
    let key = signature().key();
    observed(c, &key, 1); // confidence 0.2 with the default 5 samples
    let grown = step(c, 2, "window_grown", 10);
    record(c, &grown, 10).unwrap();
    let shrunk = step(c, 1, "window_shrunk", 20);
    record(c, &shrunk, 20).unwrap();
    let rolled = rollback(c, &request(2), 20 + REST).unwrap();
    assert!(matches!(
        rolled,
        RollbackResult::RolledBack { to_version: 1, .. }
    ));
    let kept = adaptive_windows::load(c, &key).unwrap().unwrap();
    assert_eq!(kept.size, 1, "low confidence never raises concurrency");
    let rows = audits(c);
    assert_eq!(
        (
            &rows[0]["evidence"]["window_before"],
            &rows[0]["evidence"]["window_after"]
        ),
        (&serde_json::json!(1), &serde_json::json!(1))
    );

    // A confident window that fell back to L0 keeps L0 through a rollback.
    let mut db = TempDb::new("policy-versions-fallback");
    let c = db.connection();
    observed(c, &key, 5);
    let a = step(c, 2, "window_grown", 10);
    record(c, &a, 10).unwrap();
    let b = step(c, 3, "window_grown", 20);
    record(c, &b, 20).unwrap();
    c.execute(
        "UPDATE policy_adaptive_windows SET window_size=1,last_reason='fallback_l0',
           fallback_reason='swap_growth_regression' WHERE signature_key=?1",
        [&key],
    )
    .unwrap();
    rollback(c, &request(2), 20 + REST).unwrap();
    let fallen = adaptive_windows::load(c, &key).unwrap().unwrap();
    assert_eq!(
        (fallen.size, fallen.fallback),
        (1, Some(FallbackReason::SwapGrowthRegression))
    );
    let rows = audits(c);
    assert_eq!(
        rows[0]["evidence"]["fallback_reason"],
        "swap_growth_regression"
    );
    assert_eq!(rows[0]["evidence"]["window_after"], 1);
}

/// R-013 with SRS 11.6: a rollback inside `adaptive_interval_ms` of the
/// window's last change keeps the compare-and-set (the previous version is
/// active again, one audit row) but moves the window neither up nor down:
/// its audit records `window_after = window_before`.
#[test]
fn a_rollback_inside_the_rate_limit_interval_switches_versions_but_keeps_the_window() {
    let mut db = TempDb::new("policy-versions-interval");
    let c = db.connection();
    let key = signature().key();
    observed(c, &key, 5);
    let a = step(c, 2, "window_grown", 10);
    record(c, &a, 10).unwrap();
    let b = step(c, 3, "window_grown", 20);
    record(c, &b, 20).unwrap();
    let rolled = rollback(c, &request(2), 20 + REST - 1).unwrap();
    assert!(matches!(
        rolled,
        RollbackResult::RolledBack {
            from_version: 2,
            to_version: 1,
            ..
        }
    ));
    let kept = adaptive_windows::load(c, &key).unwrap().unwrap();
    assert_eq!(
        (kept.size, kept.last_change_at_ms),
        (3, Some(20)),
        "no move, so no new change time"
    );
    assert_eq!(active(c), [(1, 1, Some(2)), (2, 0, None)]);
    let rows = audits(c);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["reason"], "policy_rolled_back");
    assert_eq!(
        (
            &rows[0]["evidence"]["window_before"],
            &rows[0]["evidence"]["window_after"],
            &rows[0]["evidence"]["policy_version_after"]
        ),
        (
            &serde_json::json!(3),
            &serde_json::json!(3),
            &serde_json::json!(1)
        )
    );
}

/// Set `learning.enabled` by its compare-and-set, as the daemon does.
fn learning(c: &mut Connection, enabled: bool, revision: u64) {
    let request = arc_ipc::governor::SetGovernorSwitchRequest {
        key: arc_ipc::governor::GovernorSwitchKey::LearningEnabled,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "d".repeat(32)),
    };
    let tx = c.transaction().unwrap();
    assert!(matches!(
        crate::governor::set_switch(&tx, &request, 30).unwrap(),
        arc_ipc::governor::GovernorMutationResult::Committed { changed: true, .. }
    ));
    tx.commit().unwrap();
}

/// SRS 11.6 (QA B3): `learning.enabled` OFF freezes every learned update, a
/// rollback included. With a version that has a parent and a rested window,
/// OFF refuses before any write: the active version, the stored window and
/// the audit rows are unchanged. ON again, the same request rolls back.
#[test]
fn a_rollback_is_refused_while_learning_is_off_and_changes_nothing() {
    let mut db = TempDb::new("policy-versions-learning-off");
    let c = db.connection();
    let key = signature().key();
    observed(c, &key, 5);
    let a = step(c, 2, "window_grown", 10);
    record(c, &a, 10).unwrap();
    let b = step(c, 3, "window_grown", 20);
    record(c, &b, 20).unwrap();
    learning(c, false, 0);
    let window = adaptive_windows::load(c, &key).unwrap().unwrap();
    let policy_rows = audits(c).len();
    assert_eq!(
        rollback(c, &request(2), 20 + REST).unwrap(),
        RollbackResult::LearningDisabled { current_version: 2 }
    );
    assert_eq!(active(c), [(1, 0, None), (2, 1, None)]);
    assert_eq!(adaptive_windows::load(c, &key).unwrap().unwrap(), window);
    assert_eq!(audits(c).len(), policy_rows, "no audit row while OFF");

    learning(c, true, 1);
    assert!(matches!(
        rollback(c, &request(2), 20 + REST).unwrap(),
        RollbackResult::RolledBack {
            from_version: 2,
            to_version: 1,
            ..
        }
    ));
    assert_eq!(active(c), [(1, 1, Some(2)), (2, 0, None)]);
    assert_eq!(adaptive_windows::load(c, &key).unwrap().unwrap().size, 2);
}
