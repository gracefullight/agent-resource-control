//! The AT-SWP-10 crash fixture: a daemon killed (SIGKILL) while a browser
//! profile waits in DELETING at the observed `browser-delete` barrier.
use crate::{
    child_watchdog,
    lab::{assert_files, Lab, PROFILE_FILES},
    native,
};
use std::{fs, path::Path};

/// Start `sweep run` in the background, wait until `profile` is DELETING at
/// the barrier, then kill the daemon (SIGKILL) and reap both.
pub fn crash_at_barrier(lab: &mut Lab, reached: &Path, profile: &Path) {
    let _ = fs::remove_file(reached);
    let mut run = lab.command(&["sweep", "run", "--now", "--kind", "browser", "--json"]);
    run.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut run = native::OwnedChild::new(run.spawn().unwrap());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !(reached.exists() && lab.ledger(profile)["state"] == "DELETING") {
        let row = lab.ledger(profile);
        assert!(
            std::time::Instant::now() < end,
            "profile DELETING at the barrier: 60 s watchdog expired: {row}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_files(profile, &PROFILE_FILES);
    let mut daemon = lab.daemon.process.take().unwrap();
    daemon.kill().unwrap();
    drop(daemon);
    child_watchdog::wait_child(&mut run.child, "interrupted sweep run").unwrap();
    // Set aside the killed daemon's socket and runtime report, as the other
    // restart fixtures do.
    let _ = fs::remove_file(lab.daemon.socket());
    let _ = fs::remove_file(lab.daemon.fixture.root.join("runtime.json"));
}
