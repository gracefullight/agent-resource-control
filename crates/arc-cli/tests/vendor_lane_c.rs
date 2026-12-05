//! Lane C of the vendor adapters (contract
//! `.arc-verify/phase-2-vendor-adapters/contract.md`). Lane C owns this
//! binary and `tests/vendor_lane_c/`; the shared harness
//! `tests/vendor_lane_support/` is contract-owned. Each test runs the
//! installed hook in a temporary HOME through built `arcctl`, a real
//! daemon and the offline `cargo` stub, and holds `coordination::serial()`.
//! `vendors` proves Pi and OpenCode through their generated files loaded by
//! bun fixture hosts; `vnd_009` the duplicate-event attribution of Claude
//! Code, Codex and Cursor.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "vendor_lane_c/extension.rs"]
mod extension;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;
#[path = "vendor_lane_c/seam.rs"]
mod seam;
#[allow(dead_code)]
#[path = "vendor_lane_support/mod.rs"]
mod vendor_lane_support;
#[path = "vendor_lane_c/vendors.rs"]
mod vendors;
#[path = "vendor_lane_c/vnd_009.rs"]
mod vnd_009;
