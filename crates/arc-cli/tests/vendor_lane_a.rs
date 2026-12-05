//! Lane A of the vendor adapters (contract
//! `.arc-verify/phase-2-vendor-adapters/contract.md`). Lane A owns this
//! binary and `tests/vendor_lane_a/`; the shared harness
//! `tests/vendor_lane_support/` is contract-owned. Each test runs the
//! installed hook in a temporary HOME through built `arcctl`, a real
//! daemon and the offline `cargo` stub, and holds `coordination::serial()`.
#![cfg(unix)]
#[path = "vendor_lane_a/antigravity.rs"]
mod antigravity;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "vendor_lane_a/grok_build.rs"]
mod grok_build;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;
#[path = "vendor_lane_a/qwen_code.rs"]
mod qwen_code;
#[path = "vendor_lane_a/seam.rs"]
mod seam;
#[path = "vendor_lane_a/common.rs"]
mod vendor_lane_a_common;
#[allow(dead_code)]
#[path = "vendor_lane_support/mod.rs"]
mod vendor_lane_support;
