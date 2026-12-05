use super::*;
use crate::gc_ledger::tests::TempDb;
use arc_ipc::governor::{GovernorMutationResult, SetGovernorSwitchRequest};
use arc_policy::learning::FallbackReason;
use GovernorSwitchKey as Key;

fn set(
    connection: &mut Connection,
    key: Key,
    enabled: bool,
    revision: u64,
) -> GovernorMutationResult {
    let request = SetGovernorSwitchRequest {
        key,
        enabled,
        expected_revision: revision,
        mutation_id: format!("{revision}-{}", "c".repeat(32)),
    };
    let tx = connection.transaction().unwrap();
    let result = crate::governor::set_switch(&tx, &request, 50).unwrap();
    tx.commit().unwrap();
    result
}

fn rows(connection: &Connection, event: &str) -> Vec<(String, serde_json::Value)> {
    connection
        .prepare("SELECT entity_id,payload_redacted_json FROM audit_events WHERE event_type=?1 ORDER BY rowid")
        .unwrap()
        .query_map([event], |r| {
            Ok((r.get(0)?, serde_json::from_str(&r.get::<_, String>(1)?).unwrap()))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// SRS 15.5: both keys default ON at revision 0; a change is a
/// compare-and-set with exactly one `policy.changed` row, a no-op set and a
/// stale revision write none, and the shared gate follows both switches.
#[test]
fn learning_keys_default_on_and_round_trip_with_one_policy_changed_row_per_change() {
    let mut db = TempDb::new("learning-switch");
    let connection = db.connection();
    for key in Key::LEARNING {
        let initial = state(connection, key).unwrap();
        assert_eq!(
            (initial.enabled, initial.revision, initial.updated_at_ms),
            (true, 0, None)
        );
        assert!(!key.is_sweep() && key.is_learning());
    }
    assert_eq!(gate(connection).unwrap(), LearningGate::default());
    assert!(matches!(
        set(connection, Key::TrafficAdaptive, false, 0),
        GovernorMutationResult::Committed { changed: true, .. }
    ));
    assert!(gate(connection).unwrap().learning_active());
    assert!(!gate(connection).unwrap().adaptive_active());
    assert!(matches!(
        set(connection, Key::TrafficAdaptive, false, 1),
        GovernorMutationResult::Committed { changed: false, .. }
    ));
    assert!(matches!(
        set(connection, Key::LearningEnabled, false, 5),
        GovernorMutationResult::Conflict { .. }
    ));
    assert!(matches!(
        set(connection, Key::LearningEnabled, false, 0),
        GovernorMutationResult::Committed { changed: true, .. }
    ));
    assert!(!gate(connection).unwrap().learning_active());
    let changes = rows(connection, "policy.changed");
    let entities: Vec<&str> = changes.iter().map(|(e, _)| e.as_str()).collect();
    assert_eq!(entities, ["traffic.adaptive", "learning.enabled"]);
    assert_eq!(changes[1].1["before"]["enabled"], true);
    assert_eq!(changes[1].1["after"]["enabled"], false);
    // Other keys are not served here.
    assert!(state(connection, Key::SweeperEnabled).is_err());
}

/// POL-004: a learned change writes one `policy.changed` row with its reason
/// and evidence under the `policy.learning` entity, never a switch entity.
#[test]
fn a_learned_change_is_audited_with_its_evidence_and_policy_version() {
    let mut db = TempDb::new("learning-audit");
    let connection = db.connection();
    let mut evidence = LearnedEvidence::new("BUILD|GRADLE|-|macos-aarch64");
    evidence.window_before = Some(2);
    evidence.window_after = Some(1);
    evidence.sample_count = 6;
    evidence.confidence_permille = 900;
    evidence.fallback_reason = Some(FallbackReason::SwapGrowthRegression);
    audit(connection, LearningReason::WindowShrunk, &evidence, 70).unwrap();
    let changes = rows(connection, "policy.changed");
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].0, AUDIT_ENTITY);
    assert_eq!(changes[0].1["reason"], "window_shrunk");
    assert_eq!(changes[0].1["evidence"]["window_before"], 2);
    assert_eq!(
        changes[0].1["evidence"]["policy_version"],
        "arc-l1-learning-v1"
    );
    assert_eq!(rows(connection, AUDIT_EVENT).len(), 1);
    let mut invalid = evidence;
    invalid.confidence_permille = 1001;
    assert!(audit(connection, LearningReason::WindowShrunk, &invalid, 71).is_err());
}

#[test]
fn the_installed_tuning_is_valid_and_defaults_apply_otherwise() {
    let invalid = PolicyTuning {
        ewma_alpha: 0.0,
        ..PolicyTuning::default()
    };
    assert!(!install_tuning(invalid));
    assert!(tuning().is_valid());
}

/// SRS 15.5 L2133 (`traffic.foreground_priority`): default ON at revision
/// 0 on the same compare-and-set route, one `policy.changed` row per change,
/// none for a no-op or a stale revision. It is not a learning gate key.
#[test]
fn foreground_priority_defaults_on_and_is_a_compare_and_set_with_one_row_per_change() {
    let mut db = TempDb::new("foreground-switch");
    let connection = db.connection();
    let key = Key::ForegroundPriority;
    assert!(key.is_phase4() && !key.is_learning() && !key.is_sweep());
    assert!(Key::POLICY.contains(&key));
    let initial = state(connection, key).unwrap();
    assert_eq!(
        (initial.enabled, initial.revision, initial.updated_at_ms),
        (true, 0, None)
    );
    assert!(matches!(
        set(connection, key, false, 0),
        GovernorMutationResult::Committed { changed: true, .. }
    ));
    assert!(matches!(
        set(connection, key, true, 0),
        GovernorMutationResult::Conflict { .. }
    ));
    assert!(matches!(
        set(connection, key, false, 1),
        GovernorMutationResult::Committed { changed: false, .. }
    ));
    assert!(matches!(
        set(connection, key, true, 1),
        GovernorMutationResult::Committed { changed: true, .. }
    ));
    let after = state(connection, key).unwrap();
    assert_eq!((after.enabled, after.revision), (true, 2));
    let changes = rows(connection, "policy.changed");
    let entities: Vec<&str> = changes.iter().map(|(e, _)| e.as_str()).collect();
    assert_eq!(entities, ["traffic.foreground_priority"; 2]);
    // The learning gate does not read this key.
    assert_eq!(gate(connection).unwrap(), LearningGate::default());
}
