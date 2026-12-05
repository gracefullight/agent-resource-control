//! Lane B, Local Docker Sweep (SRS 12.15): built `arcctl` against a real
//! resident daemon whose only docker is the offline stub named by
//! `ARC_DOCKER_PATH` (`sweep_docker/docker-stub.sh`). The stub serves
//! fixture state and records every call; ages come from fixture timestamps
//! and ARC's seeded first observations, never from waiting.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "sweep_docker/compat.rs"]
mod compat;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_docker/stub.rs"]
mod stub;
#[path = "sweep_docker/support.rs"]
mod support;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
#[path = "sweep_docker/targets.rs"]
mod targets;
#[path = "sweep_docker/volumes.rs"]
mod volumes;
