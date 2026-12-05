//! Lane C, Anonymous Usage Statistics (SRS 17.5, ADR-017, AT-SWP-21):
//! built `arcctl` against a real resident daemon that posts to a loopback
//! HTTPS receiver trusting only the committed fixture CA, passed through
//! explicit configuration (`ARC_TELEMETRY_ENDPOINT`, `ARC_TELEMETRY_CA_FILE`).
//! Nothing is ever sent to a non-loopback address.
#![cfg(unix)]
#[path = "sweep_telemetry/acceptance.rs"]
mod acceptance;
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
