//! SWP-032, AT-SWP-20 (remote context): the compatibility check on the
//! configured executable, the scheme-only endpoint classification and the
//! readable unavailable reasons with the last and next check.
use crate::{
    coordination,
    stub::{Engine, LOCAL, PRUNE_CALL},
    support::{sorted, start},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::sweep::docker::{UnavailableReason, CHECK_PERIOD_MS};
use std::time::{Duration, Instant};

fn status(daemon: &SweepDaemon) -> serde_json::Value {
    daemon.json(&["sweep", "docker", "status"])
}

fn run_reason(daemon: &SweepDaemon, reason: UnavailableReason, wire: &str) {
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "docker"]);
    assert_eq!(run["result"]["gate"], "docker unavailable", "{run}");
    assert_eq!(run["result"]["deleted"], 0, "{run}");
    let read = status(daemon);
    assert_eq!(read["available"], false, "{read}");
    assert_eq!(read["reason"], wire, "{read}");
    assert_eq!(read["message"], reason.message(), "{read}");
    let human = SweepDaemon::stdout(&daemon.arcctl(&["sweep", "docker", "status"]));
    assert!(
        human.contains(reason.message()) && human.contains("Next check:"),
        "{human}"
    );
}

#[test]
fn at_swp_20_remote_contexts_permission_and_incompatible_engines_are_unavailable() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    engine.context("ssh://build01");
    let daemon = prepared
        .with_env("ARC_DOCKER_PATH", engine.executable.clone())
        .start();
    let read = status(&daemon);
    assert_eq!(read["reason"], "remote_context", "{read}");
    let (last, next) = (
        read["last_checked_at_ms"].as_u64().unwrap(),
        read["next_check_at_ms"].as_u64().unwrap(),
    );
    assert_eq!(next - last, CHECK_PERIOD_MS);
    run_reason(&daemon, UnavailableReason::RemoteContext, "remote_context");
    engine.context("tcp://10.1.2.3:2376");
    run_reason(&daemon, UnavailableReason::RemoteContext, "remote_context");
    // A remote engine is never contacted: only the context was read.
    assert!(
        engine
            .calls()
            .iter()
            .all(|c| c.starts_with("context inspect")),
        "{:?}",
        engine.calls()
    );
    let switch = daemon.json(&["switch", "get", "sweeper.docker"]);
    assert_eq!(switch["enabled"], true, "stored ON; unavailable: {switch}");
    assert!(SweepDaemon::stdout(&daemon.arcctl(&["status"])).ends_with("Sweeper off.\n"));

    engine.context(LOCAL);
    engine.version_error(Some(
        "permission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock",
    ));
    run_reason(
        &daemon,
        UnavailableReason::PermissionDenied,
        "permission_denied",
    );
    engine.version_error(None);
    // API 1.41 (Docker 20.10-22.x) has no anonymous-volume label.
    engine.version("1.41");
    run_reason(&daemon, UnavailableReason::Incompatible, "incompatible");

    // Back to a compatible local engine: available, the sweep runs.
    engine.version("1.46");
    let run = daemon.json(&["sweep", "run", "--now", "--kind", "docker"]);
    assert!(run["result"].get("gate").is_none(), "{run}");
    let read = status(&daemon);
    assert_eq!(
        (read["available"].clone(), read.get("reason")),
        (true.into(), None),
        "{read}"
    );
    assert!(SweepDaemon::stdout(&daemon.arcctl(&["status"])).ends_with("Sweeper on.\n"));
    let calls = engine.calls();
    for expected in [
        "context inspect --format {{json .Endpoints.docker.Host}}",
        "version --format {{json .}}",
        "system df --format {{json .}}",
    ] {
        assert!(calls.iter().any(|c| c == expected), "{expected}: {calls:?}");
    }
    assert_eq!(sorted(&engine.destructive_calls()), [PRUNE_CALL]);
    engine.assert_no_unexpected_calls();
}

#[test]
fn a_configured_docker_that_does_not_exist_is_not_found() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    let missing = prepared.bin.join("docker-missing");
    let daemon = prepared.with_env("ARC_DOCKER_PATH", missing).start();
    run_reason(&daemon, UnavailableReason::NotFound, "not_found");
}

#[test]
fn a_started_daemon_checks_compatibility_without_any_request() {
    let _serial = coordination::serial();
    let (_daemon, engine) = start();
    let end = Instant::now() + Duration::from_secs(60);
    let calls = loop {
        let calls = engine.calls();
        if calls.iter().any(|call| call == PRUNE_CALL) {
            break calls;
        }
        assert!(
            Instant::now() < end,
            "watchdog: startup Docker calls {calls:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(
        calls[0],
        "context inspect --format {{json .Endpoints.docker.Host}}"
    );
    assert_eq!(calls[1], "version --format {{json .}}");
    assert_eq!(calls[2], "system df --format {{json .}}");
    assert_eq!(engine.destructive_calls(), [PRUNE_CALL]);
    engine.assert_no_unexpected_calls();
}

#[test]
fn the_call_log_counts_rejected_docker_deletion_aliases() {
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    let aliases = [
        ["image", "rm", "protected-image"],
        ["container", "rm", "protected-container"],
        ["image", "remove", "protected-image"],
        ["container", "remove", "protected-container"],
        ["volume", "remove", "protected-volume"],
    ];
    for args in aliases {
        let mut command = std::process::Command::new(&engine.executable);
        command
            .env_clear()
            .env("HOME", &prepared.home)
            .env("PATH", &prepared.path)
            .args(args);
        crate::instrumentation::forward(&mut command);
        let output = crate::child_watchdog::output(&mut command, "offline Docker stub").unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
    }
    let expected = aliases.map(|args| args.join(" "));
    assert_eq!(engine.destructive_calls(), expected);
    assert_eq!(engine.unexpected_calls(), expected);
}
