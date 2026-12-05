//! SWP-025 items 1 and 2 through the user's path: the built `arcctl exec --
//! docker run ...` (DET-011 classifies the proven local engine), the real
//! daemon, then `arcctl sweep scan|inventory|run|history|metrics`. Ages
//! come from fixture timestamps (the Docker pass reads no cadence clock);
//! the ARC-created rule needs no age at all: its Job has ended.
use crate::{
    coordination,
    local_exec::{exec, exec_host, local_engine},
    stub::{assert_delete_audits, days_ago, hex_id, rows, short, Engine, PRUNE_CALL},
    support::{destructive_since, entry, history, start, wait_first_pass},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::sweep::docker as wire;
use serde_json::Value;
use std::path::PathBuf;

const ANONYMOUS: (&str, &str) = ("com.docker.volume.anonymous", "");

fn rig() -> (SweepDaemon, Engine) {
    let (daemon, engine) = start();
    wait_first_pass(&daemon, &engine);
    (daemon, engine)
}

fn sweep(daemon: &SweepDaemon) -> Value {
    daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone()
}

fn jobs(daemon: &SweepDaemon) -> Vec<Value> {
    rows(
        &daemon.fixture.database,
        "SELECT id, locality, state, finished_at FROM jobs ORDER BY created_at",
    )
}

fn artifact_dir(daemon: &SweepDaemon, job: &Value) -> PathBuf {
    let data = daemon.fixture.database.parent().unwrap();
    data.join(wire::ARTIFACTS_DIR)
        .join(job["id"].as_str().unwrap())
}

fn artifact_rows(daemon: &SweepDaemon) -> Vec<Value> {
    rows(
        &daemon.fixture.database,
        "SELECT resource_type, resource_identity, canonical_path, ownership_level, state
         FROM resource_objects WHERE resource_type IN
         ('docker_container_artifact','docker_artifact_volume') ORDER BY resource_type, resource_identity",
    )
}

fn inventory_entry(daemon: &SweepDaemon, id: &str) -> Value {
    let inventory = daemon.json(&["sweep", "inventory", "--kind", "docker"]);
    entry(
        inventory["entries"].as_array().unwrap(),
        &format!("container {}", short(id)),
    )
}

/// The position of `call` in the daemon's call log.
fn position(engine: &Engine, call: &str) -> usize {
    let calls = engine.calls();
    calls
        .iter()
        .position(|c| c == call)
        .unwrap_or_else(|| panic!("{call} not in {calls:?}"))
}

/// SWP-025 item 1, the switches and the 12.15 exclusion, on one daemon: an
/// ARC-created container is listed, kept while `sweeper.scan_only` is ON or
/// `sweeper.docker` is OFF, then removed with an individual `rm` followed by
/// one `volume rm` per recorded anonymous volume and an Estimated reclaim;
/// an ARC-created container labelled `arc.protect=true` is never removed.
#[test]
fn swp_025_item_1_arc_created_container_is_removed_with_its_volumes_only_when_allowed() {
    let _serial = coordination::serial();
    let (daemon, engine) = rig();
    let database = daemon.fixture.database.clone();
    let local = local_engine(&daemon);
    let (arc, data, cache) = (hex_id(1), hex_id(2), hex_id(3));
    let (kept, kept_volume) = (hex_id(4), hex_id(5));
    let protect = [("arc.protect", "true")];
    engine.on_run(&kept, "db", &protect, &[(&kept_volume, "9kB")], 90, &[]);
    exec(&daemon, &local, true, &["docker", "run", "app:db"]);
    engine.on_run(
        &arc,
        "web",
        &[],
        &[(&data, "2.5kB"), (&cache, "1kB")],
        4096,
        &[],
    );
    exec(&daemon, &local, true, &["docker", "run", "app:dev"]);

    // The user's argv reached Docker unchanged, plus each Job's ARC-private
    // cidfile, which holds the id the CLI wrote.
    assert_eq!(engine.exec_calls(), ["run app:db", "run app:dev"]);
    let jobs = jobs(&daemon);
    assert_eq!(jobs.len(), 2, "{jobs:?}");
    let cidfiles: Vec<PathBuf> = jobs
        .iter()
        .map(|job| {
            assert_eq!(job["locality"], "LOCAL_CONTAINER", "{jobs:?}");
            assert!(job["finished_at"].is_i64(), "{jobs:?}");
            artifact_dir(&daemon, job).join(wire::CIDFILE)
        })
        .collect();
    let logged: Vec<String> = cidfiles
        .iter()
        .map(|p| p.to_str().unwrap().to_owned())
        .collect();
    assert_eq!(engine.cidfiles(), logged);
    assert_eq!(std::fs::read_to_string(&cidfiles[1]).unwrap(), arc);

    // Listed by a scan (recording only) as an ARC-created candidate.
    let skip = engine.destructive_calls().len();
    let scan = daemon.json(&["sweep", "scan", "--kind", "docker"])["result"].clone();
    assert_eq!(scan["state"], "observed", "{scan}");
    assert!(scan["candidates"].as_u64() >= Some(2), "{scan}");
    let listed = inventory_entry(&daemon, &arc);
    assert_eq!(
        listed["catalogue_class"],
        wire::CLASS_ARC_CONTAINER,
        "{listed}"
    );
    assert_eq!(listed["state"], "ELIGIBLE", "{listed}");
    assert!(listed.get("protection_reason").is_none(), "{listed}");
    // The inventory names the origin and the recorded anonymous volumes.
    let mut volumes = vec![data.clone(), cache.clone()];
    volumes.sort();
    assert_eq!(listed["origin"], "arc_created", "{listed}");
    assert_eq!(listed["anonymous_volumes"], serde_json::json!(volumes));
    let held = inventory_entry(&daemon, &kept);
    assert_eq!(
        held["protection_reason"],
        wire::PROTECTION_PROTECTED_LABEL,
        "{held}"
    );
    assert!(destructive_since(&engine, skip).is_empty());
    // Recorded with its anonymous volumes and ATTESTED ownership.
    let recorded = |container: &str, volumes: &[&String], job: &Value| {
        let mut expected: Vec<Value> = volumes
            .iter()
            .map(|v| {
                serde_json::json!({"resource_type": "docker_artifact_volume",
                    "resource_identity": format!("{container}/{v}"), "canonical_path": v,
                    "ownership_level": "ATTESTED", "state": "TRACKED"})
            })
            .collect();
        expected.push(
            serde_json::json!({"resource_type": "docker_container_artifact",
            "resource_identity": container, "canonical_path": job["id"],
            "ownership_level": "ATTESTED", "state": "TRACKED"}),
        );
        expected
    };
    let rows = artifact_rows(&daemon);
    for row in recorded(&arc, &[&data, &cache], &jobs[1])
        .into_iter()
        .chain(recorded(&kept, &[&kept_volume], &jobs[0]))
    {
        assert!(rows.contains(&row), "{row} not in {rows:?}");
    }
    assert_eq!(rows.len(), 5, "{rows:?}");

    let set = |key: &str, value: &str| {
        let output = daemon.arcctl(&["switch", "set", key, value]);
        assert!(output.status.success(), "{output:?}");
    };
    // Scan only: recorded, nothing deleted (the BuildKit prune is gated too).
    set("sweeper.scan_only", "on");
    let result = sweep(&daemon);
    assert_eq!(
        (result["scan_only"].clone(), result["deleted"].clone()),
        (true.into(), 0.into()),
        "{result}"
    );
    assert!(destructive_since(&engine, skip).is_empty(), "{result}");
    assert_eq!(
        entry(&history(&daemon), &format!("container {}", short(&arc)))["state"],
        "ELIGIBLE"
    );
    // sweeper.docker OFF: the scope is skipped before any Docker command.
    set("sweeper.scan_only", "off");
    set("sweeper.docker", "off");
    let result = sweep(&daemon);
    assert_eq!(result["gate"], wire::GATE_SWITCH_OFF, "{result}");
    assert!(destructive_since(&engine, skip).is_empty(), "{result}");
    assert!(engine.exists("containers", &arc) && engine.exists("volumes", &data));

    set("sweeper.docker", "on");
    let result = sweep(&daemon);
    let mut expected = vec![
        format!("rm {arc}"),
        format!("volume rm {data}"),
        format!("volume rm {cache}"),
        PRUNE_CALL.to_owned(),
    ];
    expected.sort();
    assert_eq!(destructive_since(&engine, skip), expected, "{result}");
    // Individual calls, the container first.
    let rm = position(&engine, &format!("rm {arc}"));
    assert!(rm < position(&engine, &format!("volume rm {data}")));
    assert!(rm < position(&engine, &format!("volume rm {cache}")));
    assert!(!engine.exists("containers", &arc));
    assert!(!engine.exists("volumes", &data) && !engine.exists("volumes", &cache));
    assert!(engine.exists("containers", &kept) && engine.exists("volumes", &kept_volume));
    // The BuildKit prune reclaimed 0 B, which is not counted as a delete.
    assert_eq!(result["deleted"], 3, "{result}");
    assert_eq!(result["reclaimed_bytes"], 4096 + 2500 + 1000, "{result}");

    // The reclaim is labelled Estimated, with gc.* audit rows for every
    // delete (plus the start-up pass's BuildKit prune).
    let entries = history(&daemon);
    for (masked, class, bytes) in [
        (
            format!("container {}", short(&arc)),
            wire::CLASS_ARC_CONTAINER,
            4096,
        ),
        (
            format!("volume {}", short(&data)),
            wire::CLASS_ARC_VOLUME,
            2500,
        ),
        (
            format!("volume {}", short(&cache)),
            wire::CLASS_ARC_VOLUME,
            1000,
        ),
    ] {
        let row = entry(&entries, &masked);
        assert_eq!(row["state"], "VERIFIED", "{row}");
        assert_eq!(row["catalogue_class"], class, "{row}");
        assert_eq!(row["estimated"], true, "{row}");
        assert_eq!(row["reclaimed_bytes"], bytes, "{row}");
        assert_eq!(
            row["last_activity_evidence"],
            wire::EVIDENCE_ARC_JOB_ENDED,
            "{row}"
        );
    }
    let held = entry(&entries, &format!("container {}", short(&kept)));
    assert_eq!(
        (
            held["state"].clone(),
            held["protection_reason"].clone(),
            held["catalogue_class"].clone()
        ),
        (
            "DISCOVERED".into(),
            wire::PROTECTION_PROTECTED_LABEL.into(),
            wire::CLASS_ARC_CONTAINER.into()
        ),
        "{held}"
    );
    assert_delete_audits(&database, 5);
    let human = SweepDaemon::stdout(&daemon.arcctl(&["sweep", "history", "--kind", "docker"]));
    assert!(
        human
            .lines()
            .any(|l| l.contains(&short(&arc)) && l.contains("Estimated")),
        "{human}"
    );
    // Fully handled artifacts are released; the protected one stays recorded.
    for row in artifact_rows(&daemon) {
        let mine = row["resource_identity"]
            .as_str()
            .unwrap()
            .starts_with(arc.as_str());
        let state = if mine { "RELEASED" } else { "TRACKED" };
        assert_eq!(row["state"], state, "{row}");
    }
    engine.assert_no_unexpected_calls();
}

/// SWP-025 item 2 and the evidence rule, on one daemon: a run on a remote
/// context records nothing; a same-named container created outside ARC 21
/// days ago (under 30 days, its anonymous volume under 90) and one another
/// process created inside the Job window are kept with no `rm` call; the
/// window-only match is INFERRED, a protected skip.
#[test]
fn swp_025_item_2_containers_not_created_by_arc_are_kept_and_remote_records_nothing() {
    let _serial = coordination::serial();
    let (daemon, engine) = rig();
    let local = local_engine(&daemon);
    let (remote, remote_volume) = (hex_id(1), hex_id(2));
    let (arc, outside, earlier, volume) = (hex_id(3), hex_id(4), hex_id(5), hex_id(6));

    // A TEST-NET address: classified by scheme only, never contacted.
    engine.on_run(&remote, "web", &[], &[(&remote_volume, "1kB")], 10, &[]);
    let output = exec_host(
        &daemon,
        "tcp://192.0.2.10:2376",
        None,
        &["docker", "run", "app:dev"],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(
        engine.cidfiles().is_empty(),
        "no cidfile on a remote context"
    );
    let remote_job = jobs(&daemon)[0].clone();
    assert_eq!(remote_job["locality"], "REMOTE", "{remote_job}");
    assert!(!artifact_dir(&daemon, &remote_job).exists());

    engine.volume(&volume, days_ago(20), &[ANONYMOUS], "3kB");
    engine.container(
        &earlier,
        "exited",
        days_ago(20),
        &hex_id(9),
        &[],
        &[&volume],
        70,
    );
    engine.on_run(&arc, "web", &[], &[], 50, &[(&outside, "web")]);
    exec(&daemon, &local, true, &["docker", "run", "app:dev"]);
    assert_eq!(engine.exec_calls(), ["run app:dev", "run app:dev"]);
    assert_eq!(engine.cidfiles().len(), 1);
    assert!(engine.exists("containers", &outside));

    let skip = engine.destructive_calls().len();
    let result = sweep(&daemon);
    // Only the container whose id the local Job's own cidfile names is removed.
    let mut expected = vec![format!("rm {arc}"), PRUNE_CALL.to_owned()];
    expected.sort();
    assert_eq!(destructive_since(&engine, skip), expected, "{result}");
    for id in [&outside, &earlier, &remote] {
        assert!(engine.exists("containers", id), "{id}");
        assert!(
            engine
                .calls()
                .iter()
                .all(|c| !c.contains(id.as_str()) || c.starts_with("container inspect")),
            "{:?}",
            engine.calls()
        );
    }
    assert!(engine.exists("volumes", &volume) && engine.exists("volumes", &remote_volume));
    assert!(engine.calls().iter().all(|c| !c.starts_with("volume rm")));
    let entries = history(&daemon);
    // The time-window match alone is INFERRED: a protected skip, never ARC's.
    let inferred = entry(&entries, &format!("container {}", short(&outside)));
    assert_eq!(
        (
            inferred["state"].clone(),
            inferred["protection_reason"].clone()
        ),
        ("DISCOVERED".into(), wire::PROTECTION_ORIGIN_INFERRED.into()),
        "{inferred}"
    );
    assert_eq!(inferred["catalogue_class"], wire::CLASS_CONTAINER);
    assert_eq!(
        rows(
            &daemon.fixture.database,
            &format!(
                "SELECT ownership_level FROM resource_objects
                 WHERE resource_type='docker_container' AND resource_identity='{outside}'"
            ),
        ),
        [serde_json::json!({"ownership_level": "INFERRED"})]
    );
    // A scan's inventory never marks it ARC-created.
    daemon.json(&["sweep", "scan", "--kind", "docker"]);
    let listed = inventory_entry(&daemon, &outside);
    assert!(listed.get("origin").is_none(), "{listed}");
    assert!(listed.get("anonymous_volumes").is_none(), "{listed}");
    // The older one and the remote run's follow the engine rules only: no
    // candidate yet, and nothing of the remote run was recorded.
    for id in [&earlier, &remote] {
        assert!(entries
            .iter()
            .all(|e| e["masked_path"] != format!("container {}", short(id))));
    }
    let recorded: Vec<Value> = artifact_rows(&daemon);
    assert!(
        recorded
            .iter()
            .all(|row| row["resource_identity"] == arc.as_str()),
        "{recorded:?}"
    );
    let metrics = daemon.json(&["sweep", "metrics"]);
    assert!(
        metrics["gc.skipped.protected"].as_u64() >= Some(1),
        "{metrics}"
    );
    engine.assert_no_unexpected_calls();
}
