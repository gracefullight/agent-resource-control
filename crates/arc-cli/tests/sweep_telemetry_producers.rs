//! Lane C producers (SRS 17.5, ADR-017): the typed `sweep_completed` and
//! `sweep_unavailable` events of both sweep kinds, from the daemon's
//! scheduled cadence (the retention-tick seam, no `run --now`) and from the
//! explicit `sweep.run` path, one event per pass outcome, checked on the
//! bodies a loopback HTTPS receiver actually got. Its own target keeps the
//! `sweep_telemetry` binary inside its time limit.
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
#[path = "sweep_telemetry/producers.rs"]
mod producers;
#[path = "sweep_telemetry/receiver.rs"]
mod receiver;
#[path = "sweep_telemetry/support.rs"]
mod support;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
