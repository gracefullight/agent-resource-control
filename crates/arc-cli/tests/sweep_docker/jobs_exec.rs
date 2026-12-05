//! SWP-035 item 2 through the built `arcctl exec -- docker build|run`: the
//! classification records an ARC Job for a proven local engine only, and that
//! Job keeps the image the stub's engine retagged (`docker build`) or ran in
//! a container the engine's event history records (`docker run --rm`, which
//! leaves no container). macOS only: a local engine
//! is proven by the listener inventory the Phase 2 fixture injects through
//! `DYLD_INSERT_LIBRARIES`; no other platform has a listener inventory.
use crate::{
    coordination,
    jobs::start,
    local_exec::{exec, local_engine},
    stub::{days_ago, first_observed, image_id, rows, seed, short, PRUNE_CALL},
    support::{destructive_since, entry, history},
};
use arc_ipc::sweep::docker as wire;

#[test]
fn swp_035_item_2_local_exec_docker_build_and_run_jobs_keep_the_images_they_used() {
    let _serial = coordination::serial();
    let (daemon, engine) = start();
    let database = daemon.fixture.database.clone();
    let local = local_engine(&daemon);
    // Four images, built long ago and first seen 40 days ago: with no
    // evidence of use each is older than the 30 day limit. ARC's history is
    // seeded before the engine shows them, so no pass can observe them first.
    let (built, unproven, untouched, ran) = (image_id(1), image_id(2), image_id(3), image_id(4));
    let images = [
        (&built, "app:built"),
        (&unproven, "app:unproven"),
        (&untouched, "app:untouched"),
        (&ran, "app:ran"),
    ];
    let mut sql = String::new();
    for (id, _) in images {
        sql.push_str(&first_observed(wire::RESOURCE_IMAGE, id, days_ago(40)));
    }
    seed(&database, &sql);
    for (id, tag) in images {
        engine.image(id, &[tag], 1000, &[]);
        engine.retag_on_build(tag, id, 1000);
    }

    exec(
        &daemon,
        &local,
        true,
        &["docker", "build", "-t", "app:built", "."],
    );
    exec(
        &daemon,
        &local,
        false,
        &["docker", "build", "-t", "app:unproven", "."],
    );
    exec(&daemon, &local, true, &["docker", "run", "--rm", "app:ran"]);
    // A run on an unproven engine is no local use: its container create is
    // in the engine's history, but inside no LOCAL_CONTAINER Job window.
    exec(
        &daemon,
        &local,
        false,
        &["docker", "run", "--rm", "app:untouched"],
    );
    // The exec'd calls reached the stub, in its own log, not the daemon's.
    assert_eq!(
        engine.exec_calls(),
        [
            "build -t app:built .",
            "build -t app:unproven .",
            "run --rm app:ran",
            "run --rm app:untouched"
        ]
    );
    // Recorded as ARC Jobs. A proven local engine is a LOCAL_CONTAINER Job for
    // the build and for the run; an unproven one is uncertain, never local.
    let jobs = rows(
        &database,
        "SELECT job_class, locality, state FROM jobs ORDER BY created_at, id",
    );
    assert_eq!(jobs.len(), 4, "{jobs:?}");
    for (index, local_use) in [(0, true), (1, false), (2, true), (3, false)] {
        assert_eq!(jobs[index]["state"], "SUCCEEDED", "{jobs:?}");
        if local_use {
            assert_eq!(jobs[index]["job_class"], "BUILD", "{jobs:?}");
            assert_eq!(jobs[index]["locality"], "LOCAL_CONTAINER", "{jobs:?}");
        } else {
            assert_ne!(jobs[index]["locality"], "LOCAL_CONTAINER", "{jobs:?}");
        }
    }

    let skip = engine.destructive_calls().len();
    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();
    // The engine tagged `built`, and created a container from `ran`, inside
    // LOCAL_CONTAINER Job windows, so both were used just now. The retag and
    // the run outside any such Job keep their 40 day first observation and
    // those images are removed.
    let mut expected = vec![
        format!("rmi {unproven}"),
        format!("rmi {untouched}"),
        PRUNE_CALL.to_owned(),
    ];
    expected.sort();
    assert_eq!(destructive_since(&engine, skip), expected, "{result}");
    assert!(engine.exists("images", &built));
    assert!(engine.exists("images", &ran));
    // The daemon read the engine's container history of each Job window.
    assert!(
        engine
            .calls()
            .iter()
            .any(|call| call.starts_with("events --since ")),
        "{:?}",
        engine.calls()
    );
    let entries = history(&daemon);
    for id in [&built, &ran] {
        assert!(
            entries
                .iter()
                .all(|e| e["masked_path"] != format!("image {}", short(id))),
            "a recently used image is not a candidate: {entries:?}"
        );
    }
    for id in [&unproven, &untouched] {
        let row = entry(&entries, &format!("image {}", short(id)));
        assert_eq!(row["estimated"], true);
        assert_eq!(row["last_activity_evidence"], wire::EVIDENCE_FIRST_OBSERVED);
    }
}
