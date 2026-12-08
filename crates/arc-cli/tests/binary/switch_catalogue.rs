//! Switch-catalogue Lane A (`traffic.enabled`, `traffic.detect_*`, §7.3
//! L622 and L625; contract `.arc-verify/switch-catalogue/contract.md`)
//! through built `arcctl`, a real resident daemon (`plugins_daemon`), the
//! offline `cargo` stub on an explicit PATH and hooks installed by built
//! `arcctl hooks install` in a temporary HOME. Every process gets a cleared
//! environment, the fixture's HOME, PATH, socket and database paths and
//! LLVM_PROFILE_FILE; the daemon, every background job and the fixture
//! directory are removed on drop. Lane A owns this file in wave 2.
//!
//! One named test, `lane_a_switches_on_the_user_job_path`, runs every case
//! on one daemon so the fixture start, the hook installs and the daemon's
//! first job are paid once (closing-list items in
//! `docs/requirements/closing.md` "§15.5 switch catalogue and §7.3 Governor
//! clauses"; each case names its items):
//! - `governor_off::l625_governor_off_installed_claude_code_and_codex_hooks_forward_nothing`
//! - `traffic::traffic_enabled_off_runs_build_test_and_lint_once_unqueued_and_on_restores_queueing`
//! - `detect::each_detect_switch_records_only_its_class_unknown_observe_on_every_route`
//! - `governor_off::l622_governor_off_admits_and_queues_no_build_test_or_lint_job_on_any_route`
use crate::plugins_daemon::Daemon;

#[path = "switch_catalogue/detect.rs"]
mod detect;
#[allow(clippy::duplicate_mod, dead_code)] // The plugin-switch fixtures, reused.
#[path = "plugin_switch/fixture.rs"]
mod fixture;
#[path = "switch_catalogue/governor_off.rs"]
mod governor_off;
#[path = "switch_catalogue/rig.rs"]
mod rig;
#[path = "switch_catalogue/traffic.rs"]
mod traffic;

/// Every Lane A case on one daemon with Claude Code and Codex hooks
/// installed by built `arcctl hooks install` in the fixture HOME. L625 runs
/// first because it proves that no job or row exists; every key starts at
/// its SRS 15.5 default ON, revision 0, and the Traffic cases run with the
/// Governor ON.
#[test]
fn lane_a_switches_on_the_user_job_path() {
    let rig = rig::Rig::start();
    for vendor in ["claude", "codex"] {
        crate::plugin_switch::install(&rig.daemon, vendor);
    }
    governor_off::l625_governor_off_installed_claude_code_and_codex_hooks_forward_nothing(&rig);
    traffic::traffic_enabled_off_runs_build_test_and_lint_once_unqueued_and_on_restores_queueing(
        &rig,
    );
    detect::each_detect_switch_records_only_its_class_unknown_observe_on_every_route(&rig);
    governor_off::l622_governor_off_admits_and_queues_no_build_test_or_lint_job_on_any_route(&rig);
}
