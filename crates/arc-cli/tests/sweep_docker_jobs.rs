//! Lane B, Local Docker Sweep (SRS 12.15), SWP-035 item 2: ARC Job records of
//! `docker build` and `docker run` count as use of the images and volumes they
//! touch, through the built `arcctl exec` and the offline stub of
//! `sweep_docker/docker-stub.sh`. Its own target keeps `sweep_docker` inside
//! the per-binary time limit.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "sweep_docker/jobs.rs"]
mod jobs;
#[cfg(target_os = "macos")]
#[path = "sweep_docker/jobs_exec.rs"]
mod jobs_exec;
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
