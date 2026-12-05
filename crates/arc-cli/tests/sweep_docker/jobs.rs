//! SWP-035 item 2 and the Activity evidence: an ARC `LOCAL_CONTAINER` Job
//! (`docker build`/`docker run`) is last-use evidence for the image the engine
//! tagged, or the image a container created inside its window references. A Job
//! row holds no command by design, so the Job's time window is the link.
use crate::{
    coordination,
    stub::{
        days_ago, first_observed, image_id, local_container_job, seed, short, Engine, PRUNE_CALL,
    },
    support::{destructive_since, entry, history, wait_first_pass},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::sweep::docker as wire;

/// A daemon on the stub with a 100 ms retention tick, past its start pass.
pub fn start() -> (SweepDaemon, Engine) {
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    let daemon = prepared
        .with_env("ARC_DOCKER_PATH", engine.executable.clone())
        .with_env("ARC_RETENTION_INTERVAL_MS", "100")
        .start();
    wait_first_pass(&daemon, &engine);
    (daemon, engine)
}

#[test]
fn a_job_window_around_the_engines_tag_time_is_the_image_last_use_shown_in_activity() {
    let _serial = coordination::serial();
    let (daemon, engine) = start();
    let database = daemon.fixture.database.clone();
    let (linked, unlinked) = (image_id(1), image_id(2));
    // Both were built 400 days ago and first seen 60 days ago. The engine
    // tagged `linked` 40 days ago, inside a docker build Job that ended 39
    // days ago, and `unlinked` 50 days ago, inside no Job. ARC's history is
    // seeded before the engine shows the images, so no pass can observe them
    // first.
    let mut sql = String::new();
    for id in [&linked, &unlinked] {
        sql.push_str(&first_observed(wire::RESOURCE_IMAGE, id, days_ago(60)));
    }
    sql.push_str(&local_container_job(days_ago(41), days_ago(39)));
    seed(&database, &sql);
    engine.image_tagged(&linked, &["app:linked"], days_ago(40), 1000);
    engine.image_tagged(&unlinked, &["app:unlinked"], days_ago(50), 2000);
    let skip = engine.destructive_calls().len();

    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();

    let mut expected = vec![
        format!("rmi {linked}"),
        format!("rmi {unlinked}"),
        PRUNE_CALL.to_owned(),
    ];
    expected.sort();
    assert_eq!(destructive_since(&engine, skip), expected, "{result}");
    let entries = history(&daemon);
    let with_job = entry(&entries, &format!("image {}", short(&linked)));
    assert_eq!(with_job["state"], "VERIFIED");
    assert_eq!(with_job["estimated"], true);
    assert_eq!(with_job["last_activity_evidence"], wire::EVIDENCE_ARC_JOB);
    let without = entry(&entries, &format!("image {}", short(&unlinked)));
    assert_eq!(without["estimated"], true);
    assert_eq!(
        without["last_activity_evidence"],
        wire::EVIDENCE_FIRST_OBSERVED
    );
    let human = SweepDaemon::stdout(&daemon.arcctl(&["sweep", "history", "--kind", "docker"]));
    assert!(
        human.lines().any(|l| l.contains(&short(&linked))
            && l.contains(wire::EVIDENCE_ARC_JOB)
            && l.contains("Estimated")),
        "{human}"
    );
}
