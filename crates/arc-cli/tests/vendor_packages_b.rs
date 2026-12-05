//! Lane B (task-3) of cycle `phase-2-packages-sdk` (contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`): the VND-017 community
//! adapter suite. The VND-003 package tests for pi, opencode and
//! deepseek-harness live in `tests/vendor_packages_b/` but run in the
//! existing `vendor_lane_b` binary, keeping this binary under its 15 s
//! duration budget. The lane owns this binary and
//! `tests/vendor_packages_b/`; the shared harness
//! `tests/vendor_lane_support/` is contract-owned. Each test runs the
//! installed adapter in a temporary HOME through built `arcctl`, a real
//! daemon and the offline `cargo` stub, and holds `coordination::serial()`.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "vendor_packages_b/community.rs"]
mod community;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
// Read-only reuse of the previous cycle's Pi and OpenCode fixture hosts.
#[allow(dead_code)]
#[path = "vendor_lane_c/extension.rs"]
mod extension;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;
#[path = "vendor_packages_b/seam.rs"]
mod seam;
#[allow(dead_code)]
#[path = "vendor_lane_support/mod.rs"]
mod vendor_lane_support;
