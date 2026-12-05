//! Lane B of the vendor adapters (contract
//! `.arc-verify/phase-2-vendor-adapters/contract.md`). Lane B owns this
//! binary and `tests/vendor_lane_b/`; the shared harness
//! `tests/vendor_lane_support/` is contract-owned. Each test runs the
//! installed hook in a temporary HOME through built `arcctl`, a real
//! daemon and the offline `cargo` stub, and holds `coordination::serial()`.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "vendor_lane_b/command_code.rs"]
mod command_code;
#[path = "vendor_lane_b/common.rs"]
mod common;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "vendor_lane_b/deepseek_harness.rs"]
mod deepseek_harness;
// Read-only reuse of the previous cycle's Pi and OpenCode fixture hosts.
#[allow(dead_code)]
#[path = "vendor_lane_c/extension.rs"]
mod extension;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "vendor_lane_b/kiro.rs"]
mod kiro;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
// The VND-003 package tests of cycle `phase-2-packages-sdk` (contract
// `.arc-verify/phase-2-packages-sdk/contract.md`), moved here from
// `vendor_packages_b` to keep that binary under its 15 s duration budget.
#[path = "vendor_packages_b/common.rs"]
mod package_common;
#[path = "vendor_packages_b/deepseek_harness.rs"]
mod package_deepseek_harness;
#[path = "vendor_packages_b/opencode.rs"]
mod package_opencode;
#[path = "vendor_packages_b/pi.rs"]
mod package_pi;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;
#[path = "vendor_lane_b/seam.rs"]
mod seam;
#[allow(dead_code)]
#[path = "vendor_lane_support/mod.rs"]
mod vendor_lane_support;
