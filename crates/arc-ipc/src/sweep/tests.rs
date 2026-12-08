use super::*;
use crate::governor::{GovernorSwitchKey as Key, GovernorSwitchState};
use serde_json::json;

#[test]
fn health_is_off_without_an_active_target_and_follows_the_switches() {
    use SweeperHealth::*;
    // governor, enabled, scan_only, project_roots, docker
    assert_eq!(SweeperHealth::derive(true, true, false, false, false), Off);
    assert_eq!(SweeperHealth::derive(true, true, false, true, false), On);
    assert_eq!(SweeperHealth::derive(true, true, false, false, true), On);
    assert_eq!(
        SweeperHealth::derive(true, true, true, true, false),
        ScanOnly
    );
    assert_eq!(SweeperHealth::derive(true, false, false, true, true), Off);
    assert_eq!(SweeperHealth::derive(false, true, false, true, true), Off);
    for health in [Off, On, ScanOnly] {
        assert_eq!(SweeperHealth::parse(health.as_str()), Some(health));
        assert_eq!(json!(health), json!(health.as_str()));
    }
    assert_eq!(Off.sentence(), "Sweeper off.");
    assert_eq!(SweeperHealth::parse("maybe"), None);
}

#[test]
fn sweep_keys_have_their_srs_defaults_and_wire_names() {
    let defaults: Vec<(serde_json::Value, bool)> = Key::SWEEP
        .iter()
        .map(|k| (json!(k), k.default_enabled()))
        .collect();
    assert_eq!(
        defaults,
        [
            (json!("sweeper.enabled"), true),
            (json!("sweeper.scan_only"), false),
            (json!("sweeper.project_roots"), false),
            (json!("sweeper.build_artifacts"), true),
            (json!("sweeper.dependency_dirs"), false),
            (json!("sweeper.docker"), true),
            (json!("sweeper.docker_named_volumes"), false),
            (json!("telemetry.enabled"), true),
            (json!("sweeper.worktrees"), true),
            (json!("sweeper.browsers"), true),
            (json!("sweeper.processes"), true),
            (json!("sweeper.conversations"), true),
            (json!("sweeper.cache"), true),
            (json!("sweeper.shared_cache"), false),
            (json!("sweeper.disk_pressure"), true),
        ]
    );
    for key in Key::SWEEP {
        assert_eq!(json!(key), json!(key.as_str()));
        assert!(key.is_sweep());
        assert!(GovernorSwitchState::default_for(key).is_valid());
        let guessed = GovernorSwitchState {
            enabled: !key.default_enabled(),
            ..GovernorSwitchState::default_for(key)
        };
        assert!(
            !guessed.is_valid(),
            "a default never reads as the opposite value"
        );
    }
    assert!(!Key::GovernorEnabled.is_sweep() && !Key::StartRateControl.is_sweep());
    // Switch-catalogue contract: `is_sweep` is an allow-list, so no
    // catalogue key reaches sweep storage or the `sweep_switch_*` bridge.
    for key in Key::CATALOGUE {
        assert!(
            !key.is_sweep() && key.is_phase4() && key.is_catalogue(),
            "{key:?}"
        );
        assert!(!Key::SWEEP.contains(&key));
    }
}

#[test]
fn paths_are_masked_to_the_home_marker_and_two_components() {
    let home = Some("/Users/alex");
    assert_eq!(
        mask_path("/Users/alex/work/app/target", home),
        "~/…/app/target"
    );
    assert_eq!(mask_path("/Users/alex/app", home), "~/app");
    assert_eq!(mask_path("/Users/alexander/x/y/z", home), "/…/y/z");
    assert_eq!(mask_path("/opt/a", None), "/opt/a");
    assert!(!mask_path("/Users/alex/secret-project/app/target", home).contains("alex"));
}

#[test]
fn requests_and_replies_are_bounded_and_checked_against_their_request() {
    assert_eq!(
        decode_history(&serde_json::Value::Null).unwrap(),
        HistoryRequest::default()
    );
    assert!(decode_history(&json!({"limit": 0})).is_err());
    assert!(decode_history(&json!({"limit": 201})).is_err());
    let request = decode_history(&json!({"kind": "docker", "limit": 1})).unwrap();
    let entry = json!({"kind":"project","resource_type":"t","catalogue_class":"c","masked_path":"~/a",
        "state":"VERIFIED","last_activity_evidence":"e","estimated":false,"attempt_count":0,"updated_at_ms":1});
    assert!(
        decode_history_result(&json!({"entries": [entry]}), &request).is_err(),
        "kind filter"
    );
    assert!(decode_run(&json!({"kind": "project"})).is_ok());
    for kind in ["worktree", "browser", "process", "conversation", "cache"] {
        assert_eq!(
            decode_run(&json!({"kind": kind})).unwrap().kind.as_str(),
            kind
        );
    }
    assert!(decode_run(&json!({"kind": "trash"})).is_err());
    assert!(
        decode_empty(&serde_json::Value::Null).is_ok() && decode_empty(&json!({"x": 1})).is_err()
    );
    assert!(decode_capabilities(&json!({"capability": CAPABILITY})).is_ok());
    let roots =
        project::decode_roots(&json!({"action": "add", "path": "/Users/alex/work"})).unwrap();
    assert!(roots.is_mutation());
    assert!(project::decode_roots(&json!({"action": "add", "path": "work"})).is_err());
    assert!(!project::decode_roots(&json!({"action": "list"}))
        .unwrap()
        .is_mutation());
}

#[test]
fn docker_reasons_and_telemetry_items_are_fixed() {
    let status =
        docker::DockerStatus::unavailable(docker::UnavailableReason::NotConfigured, true, false);
    assert!(status.is_valid());
    let wire = json!(status);
    assert_eq!(wire["reason"], "not_configured");
    assert!(docker::decode_status(&wire).is_ok());
    let mut forged = wire.clone();
    forged["message"] = json!("something else");
    assert!(docker::decode_status(&forged).is_err());
    assert_eq!(telemetry::size_range(99_999_999), "<100MB");
    assert_eq!(telemetry::size_range(100_000_000), "100MB-1GB");
    assert_eq!(telemetry::size_range(5_000_000_000), "1-10GB");
    assert_eq!(telemetry::size_range(u64::MAX), ">10GB");
    assert_eq!(telemetry::EVENTS.len(), 4);
    let notice = project::registration_notice("/Users/alex/work", false);
    for phrase in [
        "Permanent removal",
        "30 days",
        "90 days",
        "currently OFF",
        ".env",
        "pause|remove",
    ] {
        assert!(notice.contains(phrase), "{phrase}");
    }
}
