//! Lane C (task-4) of cycle `phase-2-packages-sdk` (contract
//! `.arc-verify/phase-2-packages-sdk/contract.md`): the VND-016 verified
//! package update over the existing Codex package installed in a fixture
//! Codex profile. Lane C owns this binary and `tests/plugin_update/`. Built
//! `arcctl` and a real daemon run with a cleared environment, a temporary
//! HOME, an explicit PATH, explicit socket, database and trusted-key paths
//! and LLVM_PROFILE_FILE through the shared instrumentation helper; the
//! daemon is reaped and fixtures are removed on drop. Signing keys come
//! from fixed seeds; nothing is random but fixture names.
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
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;
#[path = "fixtures/codex_package/validator.rs"]
mod validator;

#[path = "plugin_update/apply.rs"]
mod apply;
#[path = "plugin_update/interrupt.rs"]
mod interrupt;
#[path = "plugin_update/marketplace.rs"]
mod marketplace;
#[path = "plugin_update/refusals.rs"]
mod refusals;
#[path = "plugin_update/seam.rs"]
mod seam;
#[path = "plugin_update/support.rs"]
mod support;
