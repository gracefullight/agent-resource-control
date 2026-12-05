//! Lane A (task-2) of cycle `phase-2-packages-sdk` (contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`): the VND-003 packages for claude-code, qwen-code and antigravity.
//! The lane owns this binary and `tests/vendor_packages_a/`; the shared
//! harness `tests/vendor_lane_support/` is contract-owned. Each test runs
//! the installed package's hook in a temporary HOME through built `arcctl`,
//! a real daemon and the offline `cargo` stub, and holds
//! `coordination::serial()`.
#![cfg(unix)]
#[path = "vendor_packages_a/antigravity.rs"]
mod antigravity;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "vendor_packages_a/claude_code.rs"]
mod claude_code;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;
#[path = "vendor_packages_a/qwen_code.rs"]
mod qwen_code;
#[path = "vendor_packages_a/seam.rs"]
mod seam;
#[allow(dead_code)]
#[path = "vendor_lane_support/mod.rs"]
mod vendor_lane_support;
#[path = "vendor_packages_a/common.rs"]
mod vendor_packages_a_common;
