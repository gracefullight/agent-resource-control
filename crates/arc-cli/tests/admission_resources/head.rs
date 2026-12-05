//! TRF-012/TRF-017 composed with queue-head selection (integration): a job
//! held for a resource conflict or for disk I/O pressure never stands at the
//! queue head, so jobs it does not concern are granted behind it.
use crate::rig::{Rig, HIGH_DISK_IO};

/// A dev server holds port 1024. A Test claiming that port waits
/// `wait/resource_conflict` at the front of the queue; a Lint and a Test
/// without claims, enqueued after it, are each granted and run once while it
/// stays QUEUED with no permit and no start. Under High disk I/O a Build
/// waits `wait/disk_io_pressure`; a Lint enqueued after it runs. Once the
/// port is released and the rate drops, each held job is granted and started
/// exactly once.
pub fn a_held_job_never_stalls_unrelated_jobs_queued_behind_it() {
    let rig = Rig::start(&[]);
    let server = rig.spawn("dev-server", &["vite"], &[("PORT", "1024")], true);
    rig.running(&server);

    let held = rig.spawn("test-port", &["cargo", "test"], &[("PORT", "1024")], false);
    rig.wait_decision(&held, "wait", "resource_conflict");
    for (name, argv) in [
        ("lint-behind-conflict", &["cargo", "clippy"][..]),
        ("test-behind-conflict", &["cargo", "test"][..]),
    ] {
        let job = rig.spawn(name, argv, &[], false);
        let done = rig.finish(job);
        assert!(done.success, "{name}: {}", done.output);
        assert_eq!(rig.count("starts", name), 1, "{name}");
        assert_eq!(rig.state(&held), "QUEUED", "{name}");
        assert_eq!(rig.permits(&held), 0, "{name}");
        assert_eq!(rig.count("starts", "test-port"), 0, "{name}");
    }

    rig.set_disk_io(HIGH_DISK_IO);
    let build = rig.spawn("build-disk", &["cargo", "build"], &[], false);
    rig.wait_decision(&build, "wait", "disk_io_pressure");
    let lint = rig.spawn("lint-behind-disk", &["cargo", "clippy"], &[], false);
    let done = rig.finish(lint);
    assert!(done.success, "lint-behind-disk: {}", done.output);
    assert_eq!(rig.count("starts", "lint-behind-disk"), 1);
    assert_eq!(rig.state(&build), "QUEUED");
    assert_eq!(rig.permits(&build), 0);
    assert_eq!(rig.count("starts", "build-disk"), 0);
    // SRS 11.6 (e): the running dev server is never touched by either hold.
    assert_eq!(rig.state(&server), "RUNNING");

    // The drop is observed through each held job's own grant below.
    rig.daemon.set_disk_io(0);
    rig.release(&server);
    for job in [held, build, server] {
        let name = job.name.clone();
        let done = rig.finish(job);
        assert!(done.success, "{name}: {}", done.output);
        assert_eq!(rig.count("starts", &name), 1, "{name}");
    }
    let permits = rig.daemon.rows(
        "SELECT count(*) AS n FROM permits p JOIN jobs j ON j.id=p.job_id
         WHERE j.job_class IN ('BUILD','TEST','LINT') GROUP BY p.job_id HAVING n<>1",
    );
    assert!(permits.is_empty(), "{permits:?}");
}
