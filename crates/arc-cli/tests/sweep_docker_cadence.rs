//! Lane B, Local Docker Sweep (SRS 12.15): the compatibility check on the real
//! daemon's retention schedule (SWP-032 item 1) and its failure to pass
//! (ADR-016), plus restart reconciliation of a DELETING row, against the offline stub of `sweep_docker/docker-stub.sh`. A
//! second target keeps `sweep_docker` inside its per-binary time limit.
#![cfg(unix)]
#[path = "sweep_docker/cadence.rs"]
mod cadence;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_docker/recovery.rs"]
mod recovery;
#[path = "sweep_docker/stub.rs"]
mod stub;
#[allow(dead_code)]
#[path = "sweep_docker/support.rs"]
mod support;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
