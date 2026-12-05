//! Restart reconciliation of a Docker ledger row left DELETING: a resource
//! whose identity changed while the daemon was down is never deleted.
use crate::{
    coordination,
    stub::{days_ago, first_observed, hex_id, rows, short, PRUNE_CALL},
    support::{entry, start, wait_first_pass, wait_for},
};
use arc_ipc::sweep::docker as wire;
use std::time::{Duration, Instant};

const ANONYMOUS: [(&str, &str); 1] = [("com.docker.volume.anonymous", "")];

#[test]
fn a_deleting_volume_whose_identity_changed_is_not_deleted_after_restart() {
    let _serial = coordination::serial();
    let (mut daemon, engine) = start();
    wait_first_pass(&daemon, &engine);
    let database = daemon.fixture.database.clone();
    let volume = hex_id(40);
    let created = engine.volume(&volume, days_ago(200), &ANONYMOUS, "3MB");
    let identity = format!("{volume}@{created}");
    crate::stub::seed(
        &database,
        &first_observed(wire::RESOURCE_VOLUME, &identity, days_ago(95)),
    );
    // The daemon dies inside `volume rm`, after the row entered DELETING.
    engine.kill_on_remove(true);
    let crashed = daemon.arcctl(&["sweep", "run", "--now", "--kind", "docker"]);
    assert!(!crashed.status.success(), "{crashed:?}");
    let mut dead = daemon.process.take().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    while dead.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "watchdog: daemon still running");
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(dead);
    let state = rows(
        &database,
        &format!(
            "SELECT g.state FROM gc_operations g JOIN resource_objects r ON r.id=g.resource_id \
             WHERE r.resource_identity='{identity}'"
        ),
    );
    assert_eq!(state[0]["state"], "DELETING");
    assert!(engine.exists("volumes", &volume));

    // While the daemon is down the volume is re-created under the same name.
    engine.kill_on_remove(false);
    engine.volume(&volume, days_ago(1), &ANONYMOUS, "3MB");
    let before = engine.calls().len();
    let before_destructive = engine.destructive_calls().len();
    // The SIGKILL crash left the create-new runtime report behind; the next
    // run opens its own with O_EXCL, so clear the stale per-run artifact.
    let _ = std::fs::remove_file(daemon.fixture.root.join("runtime.json"));
    daemon = daemon.start();
    let masked = format!("volume {}", short(&volume));
    let history = wait_for(&daemon, &["sweep", "history", "--kind", "docker"], |h| {
        h["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["masked_path"] == masked.as_str() && e["state"] == "FAILED")
    });
    let row = entry(history["entries"].as_array().unwrap(), &masked);
    assert_eq!(row["protection_reason"], "path changed", "{row}");
    assert!(row.get("reclaimed_bytes").is_none(), "{row}");
    assert!(engine.exists("volumes", &volume));
    let after: Vec<String> = engine.calls().into_iter().skip(before).collect();
    assert!(
        after.iter().any(|c| c.starts_with("volume inspect")),
        "{after:?}"
    );
    let destructive = crate::support::destructive_since(&engine, before_destructive);
    assert!(
        destructive.is_empty() || destructive == [PRUNE_CALL],
        "{destructive:?}"
    );
}
