//! Lane C boundaries (SRS 17.5, ADR-017, AT-SWP-21): the fixed queue cap
//! under real event producers with no endpoint, one `policy.changed` row
//! per committed `telemetry.enabled` change, and OFF committed while a send
//! is staged (the receiver holds the connection unserved), through built
//! `arcctl` and a real daemon. Its own target keeps the `sweep_telemetry`
//! binary inside its time limit.
#![cfg(unix)]
#[path = "sweep_telemetry/boundary.rs"]
mod boundary;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "sweep_telemetry/receiver.rs"]
mod receiver;
#[path = "sweep_telemetry/support.rs"]
mod support;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
