//! SWP-020 item 3 and MET-019 item 1 on the existing Docker path: the
//! offline docker stub (`sweep_docker/docker-stub.sh`, named by
//! `ARC_DOCKER_PATH`) serves one old image; ARC's first observation of it
//! is seeded 31 days back.
use crate::{
    coordination,
    stub::{days_ago, first_observed, image_id, seed, short},
    support::{entry, history, start, wait_first_pass},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::sweep::docker as wire;

/// SWP-020 item 3, MET-019 item 1: a Docker image deletion records the
/// engine's reported size, so its history line is labelled as an estimate
/// and it never enters `gc.reclaimed.allocated_bytes`, which only sums
/// measured before/after amounts (the start-up BuildKit prune is not
/// counted either).
#[test]
fn swp_020_docker_image_delete_is_an_estimate_and_not_a_measured_reclaim() {
    let _serial = coordination::serial();
    let (daemon, engine) = start();
    wait_first_pass(&daemon, &engine);
    let old = image_id(1);
    engine.image(&old, &["app:old"], 1000, &[]);
    seed(
        &daemon.fixture.database,
        &first_observed(wire::RESOURCE_IMAGE, &old, days_ago(31)),
    );
    let result = daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();
    assert_eq!(result["deleted"], 1, "{result}");
    assert!(!engine.exists("images", &old));
    let entries = history(&daemon);
    let deleted = entry(&entries, &format!("image {}", short(&old)));
    assert_eq!(deleted["state"], "VERIFIED", "{deleted}");
    assert_eq!(deleted["estimated"], true, "{deleted}");
    assert_eq!(deleted["reclaimed_bytes"], 1000, "{deleted}");
    let human = SweepDaemon::stdout(&daemon.arcctl(&["sweep", "history", "--kind", "docker"]));
    let line = human
        .lines()
        .find(|l| l.contains(&short(&old)))
        .unwrap_or_else(|| panic!("{human}"));
    assert!(line.to_lowercase().contains("estimate"), "{line}");
    let metrics = daemon.json(&["sweep", "metrics"]);
    assert_eq!(
        metrics.get("gc.reclaimed.allocated_bytes"),
        None,
        "estimated Docker bytes are not measured: {metrics}"
    );
}
