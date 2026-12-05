//! AT-SWP-19, SWP-033, SWP-035: images, containers, the BuildKit cache and
//! every exclusion, through `arcctl sweep run --now` and `sweep history`.
use crate::{
    coordination,
    stub::{
        assert_delete_audits, days_ago, first_observed, hex_id, image_id, local_container_job,
        seed, short, PRUNE_CALL,
    },
    support::{destructive_since, entry, history, start, wait_first_pass},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::sweep::docker as wire;

const COMPOSE: &str = "com.docker.compose.project";
const PROTECT: (&str, &str) = ("arc.protect", "true");

#[test]
fn at_swp_19_images_containers_exclusions_and_build_cache() {
    let _serial = coordination::serial();
    let (daemon, engine) = start();
    wait_first_pass(&daemon, &engine);
    let database = daemon.fixture.database.clone();

    let old = image_id(1);
    let young = image_id(2);
    let dangling = image_id(3);
    let used = image_id(4);
    let labelled = image_id(5);
    let compose = image_id(6);
    let held = image_id(7);
    let jobbed = image_id(8);
    let newly_seen = image_id(9);
    engine.image(&old, &["app:old"], 1000, &[]);
    engine.image(&young, &["app:young"], 2000, &[]);
    engine.image(&dangling, &[], 300, &[]);
    engine.image(&used, &["app:used"], 4000, &[]);
    engine.image(&labelled, &["app:keep"], 5000, &[PROTECT]);
    engine.image(&compose, &["shop:old"], 6000, &[]);
    engine.image(&held, &["app:held"], 7000, &[]);
    engine.image_created(&jobbed, &["app:job"], days_ago(45), 8000, &[]);
    engine.image(&newly_seen, &["app:newly-seen"], 9000, &[]);
    let (run, web) = (hex_id(10), hex_id(12));
    let (exited, created, dead, fresh) = (hex_id(20), hex_id(21), hex_id(22), hex_id(23));
    let (protected, shop_old) = (hex_id(24), hex_id(25));
    let other = image_id(99);
    engine.container(&run, "running", days_ago(41), &used, &[], &[], 1);
    engine.container(
        &web,
        "running",
        days_ago(2),
        &other,
        &[(COMPOSE, "shop")],
        &[],
        1,
    );
    engine.container(&exited, "exited", days_ago(31), &other, &[], &[], 10);
    engine.container(&created, "created", days_ago(30), &other, &[], &[], 20);
    engine.container(&dead, "dead", days_ago(35), &other, &[], &[], 30);
    engine.container(&fresh, "exited", days_ago(29), &other, &[], &[], 40);
    let stopped_at = days_ago(40);
    engine.container(&protected, "exited", stopped_at, &held, &[PROTECT], &[], 50);
    engine.container(
        &shop_old,
        "exited",
        days_ago(40),
        &compose,
        &[(COMPOSE, "shop")],
        &[],
        60,
    );
    engine.prune("Total reclaimed space: 1.5GB");
    // ARC's earlier observations, and an ARC docker build Job that ran when
    // `jobbed` was created and ended 10 days ago.
    let mut sql = String::new();
    for (id, days) in [
        (&old, 31),
        (&young, 29),
        (&used, 40),
        (&labelled, 31),
        (&compose, 31),
        (&held, 60),
        (&jobbed, 45),
    ] {
        sql.push_str(&first_observed(wire::RESOURCE_IMAGE, id, days_ago(days)));
    }
    sql.push_str(&local_container_job(days_ago(46), days_ago(10)));
    seed(&database, &sql);
    let skip = engine.destructive_calls().len();

    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();

    let mut expected = vec![
        format!("rmi {old}"),
        format!("rmi {dangling}"),
        format!("rm {exited}"),
        format!("rm {created}"),
        format!("rm {dead}"),
        PRUNE_CALL.to_owned(),
    ];
    expected.sort();
    assert_eq!(destructive_since(&engine, skip), expected, "{result}");
    assert!(engine.calls().iter().all(|c| !c.contains("system prune")));
    assert_eq!(result["deleted"], 6, "{result}");
    assert_eq!(
        result["reclaimed_bytes"],
        1000 + 300 + 10 + 20 + 30 + 1_500_000_000_u64,
        "{result}"
    );
    for id in [
        &young,
        &used,
        &labelled,
        &compose,
        &held,
        &jobbed,
        &newly_seen,
    ] {
        assert!(engine.exists("images", id), "{id}");
    }
    for id in [&run, &web, &fresh, &protected, &shop_old] {
        assert!(engine.exists("containers", id), "{id}");
    }

    let entries = history(&daemon);
    let deleted = entry(&entries, &format!("image {}", short(&old)));
    assert_eq!(deleted["state"], "VERIFIED");
    assert_eq!(deleted["estimated"], true);
    assert_eq!(deleted["reclaimed_bytes"], 1000);
    assert_eq!(
        deleted["last_activity_evidence"],
        wire::EVIDENCE_FIRST_OBSERVED
    );
    let held_row = entry(&entries, &format!("image {}", short(&held)));
    assert_eq!(held_row["estimated"], true);
    assert_eq!(held_row["last_activity_at_ms"], stopped_at / 1000 * 1000);
    assert_eq!(
        held_row["last_activity_evidence"],
        wire::EVIDENCE_CONTAINER_HISTORY
    );
    for (masked, reason) in [
        (
            format!("image {}", short(&used)),
            wire::PROTECTION_RUNNING_CONTAINER,
        ),
        (
            format!("image {}", short(&labelled)),
            wire::PROTECTION_PROTECTED_LABEL,
        ),
        (
            format!("image {}", short(&compose)),
            wire::PROTECTION_COMPOSE_RUNNING,
        ),
        (
            format!("image {}", short(&held)),
            wire::PROTECTION_CONTAINER_REFERENCE,
        ),
        (
            format!("container {}", short(&protected)),
            wire::PROTECTION_PROTECTED_LABEL,
        ),
        (
            format!("container {}", short(&shop_old)),
            wire::PROTECTION_COMPOSE_RUNNING,
        ),
    ] {
        let row = entry(&entries, &masked);
        assert_eq!(
            (row["state"].clone(), row["protection_reason"].clone()),
            ("DISCOVERED".into(), reason.into()),
            "{masked}"
        );
    }
    // Recent ARC observation or Job evidence keeps these images out of the candidate list.
    for id in [&young, &jobbed, &newly_seen] {
        assert!(entries
            .iter()
            .all(|e| e["masked_path"] != format!("image {}", short(id))));
    }
    // Every delete has a reclaimed amount and a gc.delete.completed row
    // (one more from the start-up pass's BuildKit prune).
    let verified: Vec<_> = entries
        .iter()
        .filter(|e| e["state"] == "VERIFIED")
        .collect();
    assert_eq!(verified.len(), 6);
    assert!(verified.iter().all(|e| e["reclaimed_bytes"].is_u64()));
    assert_delete_audits(&database, 7);
    let human = SweepDaemon::stdout(&daemon.arcctl(&["sweep", "history", "--kind", "docker"]));
    assert!(
        human.lines().any(|l| l.contains(&short(&old))
            && l.contains("Estimated")
            && l.contains("Permanent removal")),
        "{human}"
    );
}
