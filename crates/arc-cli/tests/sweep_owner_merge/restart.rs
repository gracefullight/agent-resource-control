//! NFR-021 item 2: lease state is reconciled after a forced daemon restart.
use crate::{child_watchdog, coordination, lab::Lab, native, rig::Rig, sweep_daemon::SweepDaemon};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};

const WATCHDOG: Duration = Duration::from_secs(60);
const BARRIER: &str = "ARC_SWEEP_START_BARRIER";

fn until(label: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + WATCHDOG;
    while !done() {
        assert!(Instant::now() < end, "{label}: 60 s watchdog expired");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Start `sweep run` and wait until `decoy` is DELETING at the observed
/// `browser-delete` barrier; the daemon then waits there.
fn at_barrier(rig: &Rig, reached: &Path, decoy: &Path) -> native::OwnedChild {
    let mut run = rig
        .lab
        .command(&["sweep", "run", "--now", "--kind", "browser", "--json"]);
    run.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let run = native::OwnedChild::new(run.spawn().unwrap());
    until("decoy DELETING at the barrier", || {
        reached.exists() && rig.lab.ledger(decoy)["state"] == "DELETING"
    });
    run
}

/// SIGKILL the daemon and reap it and the interrupted client; set aside its
/// socket and runtime report as the other restart fixtures do.
fn kill(rig: &mut Rig, mut run: native::OwnedChild) {
    let mut daemon = rig.lab.daemon.process.take().unwrap();
    daemon.kill().unwrap();
    drop(daemon);
    child_watchdog::wait_child(&mut run.child, "interrupted sweep run").unwrap();
    let _ = fs::remove_file(rig.lab.daemon.socket());
    let _ = fs::remove_file(rig.lab.daemon.fixture.root.join("runtime.json"));
}

/// NFR-021 item 2, SWP-024: one profile is shared by three vendor sessions
/// (Codex live, Claude Code, Cursor) and a decoy profile of an ended session
/// is DELETING at the observed `browser-delete` barrier. While the daemon
/// waits there, the Claude Code session exits; the daemon is SIGKILLed, and
/// with it down the Cursor session's recorded start time is changed so its
/// recorded PID (still alive) names another process, as a reused PID does.
/// Every lease is still ACTIVE in the database. After the restart, with no
/// client request, the daemon re-reads each holder by PID and start time:
/// the Codex lease stays ACTIVE, the exited and the reused-PID holders'
/// leases are ENDED, each with one `session.closed` release audit row. The
/// profile is not deleted while the Codex lease is live, and is deleted
/// once that session ends and its lease is released.
#[test]
fn nfr_021_item_2_restart_keeps_live_leases_and_releases_exited_and_reused_pid_holders() {
    let _serial = coordination::serial();
    let barrier = SweepDaemon::prepare();
    let gate = barrier.fixture.root.join("barrier");
    fs::create_dir(&gate).unwrap();
    let mut rig = Rig::new(Lab::with(barrier.with_env(BARRIER, &gate)));
    let shared = rig.lab.path("shared-profile");
    let decoy = rig.lab.path("decoy-profile");
    let codex = rig.session("codex", &shared);
    let claude = rig.session("claude-code", &shared);
    let cursor = rig.session("cursor", &shared);
    rig.session("claude-code", &decoy).end();
    let (exited, reused, live) = (
        claude.digest.clone(),
        cursor.digest.clone(),
        codex.digest.clone(),
    );
    let resource = rig.resource(&shared);
    let identity = Lab::identity(&shared);

    let run = at_barrier(&rig, &gate.join("browser-delete.reached"), &decoy);
    claude.end();
    assert_eq!(rig.lab.ledger(&shared)["protection_reason"], "shared lease");
    kill(&mut rig, run);
    rig.reuse_pid(&resource, &cursor);
    assert!(
        rig.leases(&resource).iter().all(|(_, s)| s == "ACTIVE"),
        "nothing was released before the restart: {:?}",
        rig.leases(&resource)
    );
    assert!(rig.released(&resource).is_empty());

    rig.lab.daemon.env.retain(|(name, _)| name != BARRIER);
    rig.lab.daemon = std::mem::replace(&mut rig.lab.daemon, SweepDaemon::prepare()).start();
    until("restart reconciliation of the leases", || {
        rig.lease_state(&resource, &exited) == "ENDED"
            && rig.lease_state(&resource, &reused) == "ENDED"
    });
    assert_eq!(rig.lease_state(&resource, &live), "ACTIVE");
    let released: Vec<(Value, Value)> = rig
        .released(&resource)
        .iter()
        .map(|r| (r["vendor"].clone(), r["reason"].clone()))
        .collect();
    assert_eq!(released.len(), 2, "{released:?}");
    for expected in [
        (json!("claude-code"), json!("holder exited")),
        (json!("cursor"), json!("holder pid reused")),
    ] {
        assert!(released.contains(&expected), "{released:?}");
    }
    for row in rig.released(&resource) {
        let payload = row["payload"].as_str().unwrap();
        assert!(
            ![&exited, &reused]
                .iter()
                .any(|d| payload.contains(d.as_str()))
                && !payload.contains("shared-profile"),
            "{payload}"
        );
    }

    // Eligible only once every lease is released.
    let result = rig.lab.run();
    assert_eq!(result["deleted"], 0, "{result}");
    Rig::intact(&shared);
    let row = rig.lab.ledger(&shared);
    assert_eq!(row["protection_reason"], "shared lease", "{row}");
    assert_eq!(rig.lab.ledger(&decoy)["state"], "VERIFIED");
    assert!(!decoy.exists());

    codex.end();
    cursor.end();
    rig.lab.deletes(1);
    assert!(!shared.exists());
    rig.lab.verified_row(&shared, &identity);
    assert!(rig.leases(&resource).iter().all(|(_, s)| s == "ENDED"));
    assert_eq!(rig.released(&resource).len(), 3);
}
