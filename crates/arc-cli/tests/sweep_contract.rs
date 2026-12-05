//! Phase 3 contract seams (wave 1): built `arcctl` against a real resident
//! daemon for the shared registrations each lane builds on: the sweep and
//! usage-statistics switches on `policy.set_switch`, the `sweep.*` and
//! `telemetry.status` operations, the derived sweeper health, and the three
//! safety defaults (zero roots walk nothing; an unconfigured docker is
//! unavailable and never looked up on PATH; no endpoint, nothing sent).
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_contract/seams.rs"]
mod seams;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
#[path = "sweep_contract/switch_refusal.rs"]
mod switch_refusal;
