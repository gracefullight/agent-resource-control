//! `traffic.enabled` (SRS 15.5 L2128 "local job admission/queue"):
//! closing items 1-5 of its list. A case of
//! `switch_catalogue::lane_a_switches_on_the_user_job_path`.
use super::rig::{Rig, CLASSES};

/// With the holder RUNNING on its permit, `traffic.enabled` committed OFF
/// (one `policy.changed` row, revision 1 from the default ON at 0) leaves
/// the holder running, unsignalled and on its ACTIVE permit. Each of
/// Build, Test and Lint then completes, Build and Lint through `arcctl exec`
/// and Test through `arcctl hook-exec` (the installed hooks' route),
/// although the holder holds the whole budget: it never queued,
/// holds no permit (UNRESERVED), keeps its class and Meter binding, and its
/// stub start equals running the command with ARC absent (argv, cwd,
/// environment, both streams, exit status). Committed ON again, the next
/// Test queues behind the holder and is admitted with a permit once the
/// holder exits with its own status.
pub fn traffic_enabled_off_runs_build_test_and_lint_once_unqueued_and_on_restores_queueing(
    rig: &Rig,
) {
    let key = "traffic.enabled";
    assert_eq!(
        rig.json(&["switch", "get", key, "--json"]),
        serde_json::json!({"key": key, "enabled": true, "revision": 0})
    );
    let (holder, holder_id) = rig.hold();
    assert_eq!(rig.switch(key, false), 1);
    assert_eq!(rig.changes(key), 1);

    for (index, (class, command)) in CLASSES.into_iter().enumerate() {
        let baseline = rig.run(command);
        assert_eq!(baseline.status, Some(7), "{command}: {baseline:?}");
        let source = if index == 1 {
            rig.hook_exec_source(command)
        } else {
            rig.exec_source(command)
        };
        let (ran, job) = rig.run_recorded(&source);
        assert_eq!(ran, baseline, "{source}");
        assert_eq!(job.class, class, "{source}: {job:?}");
        assert_eq!(job.uncertainty, "NONE", "{source}: {job:?}");
        assert_eq!(job.outcome, "EXITED", "{source}: {job:?}");
        assert_eq!(job.permits, 0, "{source}: {job:?}");
        assert_eq!(job.governor_mode, "UNRESERVED", "{source}: {job:?}");
        assert_eq!(job.meter_rows, 1, "{source}: {job:?}");
    }
    // The running job and its permit are untouched by the OFF commit.
    assert_eq!(rig.permit(&holder_id), "ACTIVE");
    assert_eq!(rig.job(&holder_id).outcome, "-");

    // ON restores admission: the next Test waits behind the holder.
    assert_eq!(rig.switch(key, true), 2);
    assert_eq!(rig.changes(key), 2);
    let queued = rig.background("cargo test", "queued-test");
    let queued_id = rig.queued(&queued);
    assert_eq!(rig.job(&queued_id).permits, 0);
    rig.release(holder, &holder_id);
    assert_eq!(rig.finish(queued), Some(7));
    let job = rig.job(&queued_id);
    assert_eq!(
        (job.class.as_str(), job.permits, job.governor_mode.as_str()),
        ("TEST", 1, "SCHEDULED"),
        "{job:?}"
    );
    assert_eq!(rig.permit(&queued_id), "RELEASED");
}
