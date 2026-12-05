//! TRF-012 item 1: new jobs wait while measured disk I/O pressure is high.
use crate::rig::{Rig, HIGH_DISK_IO};

/// A Build runs under Normal disk I/O. With an injected High rate (the only
/// injected input; the production sampler measures it and the production
/// classifier compares it with the internal thresholds), a new Test and a
/// new Build wait QUEUED with the decision `wait/disk_io_pressure`, take no
/// permit and start nothing, while the running Build continues and exits 0
/// unsignalled. Once the rate drops, each waiting job is admitted and
/// started exactly once.
pub fn new_build_and_test_wait_under_high_disk_io_and_resume_when_it_drops() {
    let rig = Rig::start(&[]);
    let running = rig.spawn("build-running", &["cargo", "build"], &[], true);
    rig.running(&running);

    rig.set_disk_io(HIGH_DISK_IO);
    let test = rig.spawn("test-held", &["cargo", "test"], &[], false);
    rig.wait_decision(&test, "wait", "disk_io_pressure");
    assert_eq!(rig.state(&test), "QUEUED");
    assert_eq!(rig.permits(&test), 0);
    assert_eq!(rig.count("starts", "test-held"), 0);
    // SRS 11.6 (e): the running job is never touched by the hold.
    assert_eq!(rig.state(&running), "RUNNING");
    assert!(!rig
        .decisions(&running)
        .iter()
        .any(|(_, reason)| reason == "disk_io_pressure"));
    rig.release(&running);
    let ran = rig.finish(running);
    assert!(ran.success, "{}", ran.output);
    assert_eq!(rig.count("ends", "build-running"), 1);

    let build = rig.spawn("build-held", &["cargo", "build"], &[], false);
    rig.wait_decision(&build, "wait", "disk_io_pressure");
    assert_eq!(rig.state(&build), "QUEUED");
    assert_eq!(rig.permits(&build), 0);
    assert_eq!(rig.state(&test), "QUEUED");
    assert_eq!(rig.count("starts", "test-held"), 0);

    rig.set_disk_io(0);
    for (job, name) in [(test, "test-held"), (build, "build-held")] {
        let decisions = rig.decisions(&job);
        let permits_before_finish = decisions.clone();
        let done = rig.finish(job);
        assert!(done.success, "{name}: {}", done.output);
        assert_eq!(rig.count("starts", name), 1, "{name}");
        assert!(
            permits_before_finish
                .iter()
                .any(|(kind, reason)| kind == "wait" && reason == "disk_io_pressure"),
            "{name}: {decisions:?}"
        );
    }
    let permits: Vec<serde_json::Value> = rig.daemon.rows(
        "SELECT j.job_class AS class, count(p.job_id) AS permits FROM jobs j
         LEFT JOIN permits p ON p.job_id=j.id GROUP BY j.id ORDER BY j.rowid",
    );
    assert_eq!(
        permits,
        [
            serde_json::json!({"class": "BUILD", "permits": 1}),
            serde_json::json!({"class": "TEST", "permits": 1}),
            serde_json::json!({"class": "BUILD", "permits": 1}),
        ]
    );
    let admitted = rig.daemon.rows(
        "SELECT count(*) AS n FROM policy_decisions WHERE decision='admit' AND job_id IS NOT NULL",
    );
    assert_eq!(admitted[0]["n"], 3);
}
