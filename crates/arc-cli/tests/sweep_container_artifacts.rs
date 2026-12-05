//! Lane B, container ephemeral artifacts (SWP-025): built `arcctl` against
//! a real resident daemon and the offline docker stub of
//! `sweep_docker/docker-stub.sh`, named by `ARC_DOCKER_PATH` and the only
//! docker on the explicit PATH. The named tests are in
//! `sweep_container_artifacts/cases.rs` (macOS: the local engine of an exec'd
//! `docker run` is proven by the Phase 2 listener-inventory fixture). The
//! host's Docker is never touched.
#![cfg(unix)]
#[cfg(target_os = "macos")]
#[path = "sweep_container_artifacts/cases.rs"]
mod cases;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[cfg(target_os = "macos")]
#[path = "sweep_docker/local_exec.rs"]
mod local_exec;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_docker/stub.rs"]
mod stub;
#[allow(dead_code)]
#[path = "sweep_docker/support.rs"]
mod support;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use arc_ipc::sweep::docker as wire;
use std::process::{Command, Stdio};
use stub::{rows, PRUNE_CALL};

/// Contract seam on existing behaviour: a read-only `arcctl exec -- docker
/// ps` is recorded as one tracked Job, reaches the stub, and the next
/// Docker pass lists no container candidate and removes nothing but the
/// BuildKit prune it always runs.
#[test]
fn seam_exec_docker_ps_records_no_deletable_container() {
    let _serial = coordination::serial();
    let (daemon, engine) = support::start();
    support::wait_first_pass(&daemon, &engine);

    let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
    command
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", &daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
        .env(arc_core::ARC_DB_PATH, &daemon.fixture.database)
        .current_dir(&daemon.home)
        .args(["exec", "--", "docker", "ps"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    instrumentation::forward(&mut command);
    let output = child_watchdog::output(&mut command, "arcctl exec docker ps").unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(engine.exec_calls(), ["ps"]);
    let jobs = rows(&daemon.fixture.database, "SELECT state FROM jobs");
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert_eq!(jobs[0]["state"], "SUCCEEDED", "{jobs:?}");

    let skip = engine.destructive_calls().len();
    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();
    assert_eq!(
        support::destructive_since(&engine, skip),
        [PRUNE_CALL],
        "{result}"
    );
    let inventory = daemon.json(&["sweep", "inventory", "--kind", "docker"]);
    let entries = inventory["entries"].as_array().unwrap();
    assert!(
        entries
            .iter()
            .all(|e| e["resource_type"] != wire::RESOURCE_CONTAINER),
        "{inventory}"
    );
}
