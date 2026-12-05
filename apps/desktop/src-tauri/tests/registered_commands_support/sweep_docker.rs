//! Phase 3 Docker Sweep through the registered `sweep_docker_status`,
//! `sweep_run` and `sweep_history` commands against a real daemon whose only
//! docker is the offline stub named by `ARC_DOCKER_PATH` (SWP-032 item 3,
//! SWP-035 item 4). The host's Docker is never touched.
use super::sweep_daemon::{call, wait_for, SweepDaemon};
use super::sweep_engine::{
    days_ago, hex_id, image_id, seed_first_observation, short, Engine, LOCAL, PRUNE_CALL,
};
use super::*;
use arc_ipc::sweep::{
    docker::{self as wire, UnavailableReason},
    ActivityEntry, GcState, HistoryResult, RunResult, SweepKind,
};

/// A daemon whose docker is the stub, started after `before` staged it.
fn start(before: impl FnOnce(&Engine)) -> (SweepDaemon, Engine) {
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    before(&engine);
    let daemon = prepared
        .with_env("ARC_DOCKER_PATH", engine.executable.clone())
        .start();
    (daemon, engine)
}

/// The registered reply of `sweep_docker_status`, as the WebView receives it.
fn status(app: &App) -> Value {
    let reply = app.invoke("sweep_docker_status", json!({})).unwrap();
    assert!(reply["received_at_ms"].is_u64(), "{reply}");
    assert!(wire::decode_status(&reply["data"]).is_ok(), "{reply}");
    reply["data"].clone()
}

fn run_docker(app: &App) -> RunResult {
    call(app, "sweep_run", json!({"request": {"kind": "docker"}}))
}

fn docker_history(app: &App) -> Vec<ActivityEntry> {
    let history: HistoryResult = call(
        app,
        "sweep_history",
        json!({"request": {"kind": "docker", "limit": 200}}),
    );
    assert!(history.entries.iter().all(|e| e.kind == SweepKind::Docker));
    history.entries
}

fn entry(entries: &[ActivityEntry], masked: &str) -> ActivityEntry {
    entries
        .iter()
        .find(|entry| entry.masked_path == masked)
        .unwrap_or_else(|| panic!("{masked} not in {entries:?}"))
        .clone()
}

/// A pass the compatibility gate stopped: nothing was deleted, and the
/// status that follows names `reason` with its sentence.
fn assert_unavailable(app: &App, reason: UnavailableReason, wire_reason: &str, sentence: &str) {
    assert_eq!(reason.message(), sentence);
    let run = run_docker(app);
    assert_eq!(run.gate.as_deref(), Some(wire::GATE_UNAVAILABLE), "{run:?}");
    assert_eq!(run.deleted, 0, "{run:?}");
    let read = status(app);
    assert_eq!(read["available"], false, "{read}");
    assert_eq!(read["reason"], wire_reason, "{read}");
    assert_eq!(read["message"], sentence, "{read}");
    // The stored switch is untouched: unavailable is derived, not switched OFF.
    assert_eq!(read["switch_enabled"], true, "{read}");
    assert_eq!(read["named_volumes_enabled"], false, "{read}");
}

/// SWP-032 item 3 through the registered command: a remote (`ssh://`)
/// context and a permission-denied socket are unavailable with their
/// sentences; a remote engine is never contacted beyond reading its context.
#[test]
fn sweep_docker_status_registered_command_reports_remote_context_and_permission_denied_from_the_stub(
) {
    let _serial = coordination::serial();
    let (daemon, engine) = start(|engine| engine.context("ssh://build01"));
    let app = App::new(daemon.bridge());

    let read = wait_for("the first compatibility verdict", || {
        let read = status(&app);
        (read["reason"] != "not_checked").then_some(read)
    });
    assert_eq!(read["available"], false, "{read}");
    assert_eq!(read["reason"], "remote_context", "{read}");
    assert_eq!(
        read["message"],
        "Remote Docker context (ssh/tcp): ARC cleans local engines only"
    );
    let (last, next) = (
        read["last_checked_at_ms"].as_u64().unwrap(),
        read["next_check_at_ms"].as_u64().unwrap(),
    );
    assert_eq!(next - last, wire::CHECK_PERIOD_MS);
    assert_unavailable(
        &app,
        UnavailableReason::RemoteContext,
        "remote_context",
        "Remote Docker context (ssh/tcp): ARC cleans local engines only",
    );
    assert!(
        engine
            .calls()
            .iter()
            .all(|call| call.starts_with("context inspect")),
        "a remote engine is only asked for its context: {:?}",
        engine.calls()
    );

    // A local socket the user may not use.
    engine.context(LOCAL);
    engine.version_error(Some(
        "permission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock",
    ));
    assert_unavailable(
        &app,
        UnavailableReason::PermissionDenied,
        "permission_denied",
        "Permission denied on Docker socket",
    );
    assert!(engine.destructive_calls().is_empty());

    // Back to a compatible local engine: available, no reason.
    engine.version_error(None);
    let run = run_docker(&app);
    assert_eq!(run.gate, None, "{run:?}");
    let read = status(&app);
    assert_eq!(read["available"], true, "{read}");
    assert!(read.get("reason").is_none() && read.get("message").is_none());
    engine.assert_no_unexpected_calls();
}

/// SWP-032 item 6 through the bridge: with no `ARC_DOCKER_PATH` Docker is
/// unavailable ("not configured") and a docker on the daemon's PATH is never
/// started.
#[test]
fn sweep_docker_status_registered_command_reports_not_configured_and_never_searches_path() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    // A working stub on PATH, deliberately not named by ARC_DOCKER_PATH.
    let engine = Engine::install(&prepared.bin);
    let daemon = prepared.start();
    let app = App::new(daemon.bridge());

    assert_unavailable(
        &app,
        UnavailableReason::NotConfigured,
        "not_configured",
        "Docker executable not configured: set ARC_DOCKER_PATH for the daemon",
    );
    assert!(engine.calls().is_empty(), "{:?}", engine.calls());
}

/// SWP-035 item 4 through the registered commands: after a Docker pass on the
/// stub, an unreferenced image unused 31 days is deleted and recorded as
/// Estimated with ARC's first observation as its evidence, and an image a
/// stopped container still references is Estimated from that container's
/// history. Both are what `sweep_history` returns.
#[test]
fn sweep_history_registered_command_labels_docker_entries_estimated_after_a_stub_docker_pass() {
    let _serial = coordination::serial();
    let (daemon, engine) = start(|_| ());
    let app = App::new(daemon.bridge());
    // The pass the daemon runs at start is over once its last step, the
    // BuildKit prune, is VERIFIED.
    wait_for("the start-up Docker pass", || {
        docker_history(&app)
            .iter()
            .any(|e| e.catalogue_class == wire::CLASS_BUILD_CACHE && e.state == GcState::Verified)
            .then_some(())
    });
    assert_eq!(engine.destructive_calls(), [PRUNE_CALL]);

    let (old, held) = (image_id(1), image_id(7));
    let stopped_at = days_ago(40);
    engine.image(&old, &["app:old"], 1000);
    engine.image(&held, &["app:held"], 7000);
    engine.container(
        &hex_id(24),
        "exited",
        stopped_at,
        &held,
        &[("arc.protect", "true")],
        50,
    );
    engine.prune("Total reclaimed space: 1.5GB");
    // ARC's earlier observations of the two images.
    seed_first_observation(&daemon.fixture.database, &old, days_ago(31));
    seed_first_observation(&daemon.fixture.database, &held, days_ago(60));
    let skip = engine.destructive_calls().len();

    let run = run_docker(&app);

    let mut destructive: Vec<_> = engine.destructive_calls().into_iter().skip(skip).collect();
    destructive.sort();
    let mut expected = vec![format!("rmi {old}"), PRUNE_CALL.to_owned()];
    expected.sort();
    assert_eq!(destructive, expected, "{run:?}");
    engine.assert_no_unexpected_calls();
    assert!(!engine.exists("images", &old));
    assert!(engine.exists("images", &held));
    assert_eq!(run.gate, None, "{run:?}");
    assert_eq!(run.deleted, 2, "{run:?}");
    assert_eq!(run.reclaimed_bytes, 1000 + 1_500_000_000, "{run:?}");

    let entries = docker_history(&app);
    let deleted = entry(&entries, &format!("image {}", short(&old)));
    assert_eq!(deleted.state, GcState::Verified);
    assert!(deleted.estimated, "{deleted:?}");
    assert_eq!(
        deleted.last_activity_evidence,
        wire::EVIDENCE_FIRST_OBSERVED
    );
    assert_eq!(deleted.reclaimed_bytes, Some(1000));
    let referenced = entry(&entries, &format!("image {}", short(&held)));
    assert_eq!(referenced.state, GcState::Discovered);
    assert_eq!(
        referenced.protection_reason.as_deref(),
        Some(wire::PROTECTION_CONTAINER_REFERENCE)
    );
    assert!(referenced.estimated, "{referenced:?}");
    assert_eq!(
        referenced.last_activity_evidence,
        wire::EVIDENCE_CONTAINER_HISTORY
    );
    assert_eq!(
        referenced.last_activity_at_ms,
        Some(stopped_at / 1000 * 1000)
    );
    for image in entries
        .iter()
        .filter(|e| e.catalogue_class == wire::CLASS_IMAGE)
    {
        assert!(
            image.estimated,
            "every Docker last use is Estimated: {image:?}"
        );
    }
}
