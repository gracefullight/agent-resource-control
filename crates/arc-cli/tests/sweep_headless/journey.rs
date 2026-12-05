//! NFR-018 item 3 and MET-018 item 1 through built `arcctl` and a real
//! resident daemon whose only docker is the offline stub and whose `git` is
//! the logging shim, so Project discovery is observable. The retention
//! schedule's first tick is an hour away and its tick file must stay absent,
//! so every scan, read and deletion below is caused by the CLI request that
//! the test makes, never by the asynchronous cadence.
use crate::{
    coordination,
    git_shim::GitShim,
    lab::{age, age_git, exists, repo, write, Lab},
    stub::{days_ago, first_observed, hex_id, image_id, rows, seed, short, Engine, PRUNE_CALL},
    sweep_daemon::SweepDaemon,
};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path};

const BIG: usize = 64 * 1024;
const SMALL: usize = 4096;
const PROTECT: (&str, &str) = ("arc.protect", "true");
/// One identity per expected member: kind, masked path, state, protection.
type Identity = (String, String, String, Option<String>);

fn lines(output: &std::process::Output) -> Vec<Value> {
    assert!(output.status.success(), "{output:?}");
    SweepDaemon::stdout(output)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// One `{kind, result}` line per kind, in `SweepKind::ALL` order; this
/// journey has no managed births, so only `(project, docker)` are returned.
fn scan(lab: &Lab, args: &[&str]) -> (Value, Value) {
    let found = lines(&lab.daemon.arcctl(args));
    let kinds: Vec<&Value> = found.iter().map(|line| &line["kind"]).collect();
    assert_eq!(
        kinds,
        [
            "project",
            "docker",
            "worktree",
            "browser",
            "process",
            "conversation",
            "cache",
        ]
        .map(|kind| json!(kind))
        .iter()
        .collect::<Vec<_>>(),
        "{args:?}: {found:?}"
    );
    (found[0]["result"].clone(), found[1]["result"].clone())
}

fn identities(entries: &Value) -> BTreeSet<Identity> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    entries
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let reason = e.get("protection_reason").map(text);
            (
                text(&e["kind"]),
                text(&e["masked_path"]),
                text(&e["state"]),
                reason,
            )
        })
        .collect()
}

fn expected(members: &[(&str, &str, &str, Option<&str>)]) -> BTreeSet<Identity> {
    members
        .iter()
        .map(|(k, p, s, r)| ((*k).into(), (*p).into(), (*s).into(), r.map(Into::into)))
        .collect()
}

/// `(candidates, protected)` of one scan result and its only scope.
fn figures(result: &Value) -> (u64, u64) {
    let scopes = result["scopes"].as_array().unwrap();
    assert_eq!(scopes.len(), 1, "{result}");
    assert_eq!(scopes[0]["candidates"], result["candidates"], "{result}");
    (
        result["candidates"].as_u64().unwrap(),
        result["protected"].as_u64().unwrap(),
    )
}

fn count(lab: &Lab, query: &str) -> u64 {
    lab.sql(query).trim().parse().unwrap()
}

fn delete_starts(lab: &Lab) -> u64 {
    count(
        lab,
        "SELECT count(*) FROM audit_events WHERE event_type='gc.delete.started'",
    )
}

/// The interrupted Docker transaction as stored: state, update time and the
/// resource identity recovery compares against.
fn transaction(lab: &Lab, identity: &str) -> Vec<Value> {
    rows(
        &lab.daemon.fixture.database,
        &format!(
            "SELECT g.id,g.state,g.updated_at,g.started_at,r.canonical_file_identity \
             FROM gc_operations g JOIN resource_objects r ON r.id=g.resource_id \
             WHERE r.resource_type='docker_container' AND r.resource_identity='{identity}'"
        ),
    )
}

fn survives(path: &Path, bytes: usize) {
    assert_eq!(
        fs::read(path).unwrap(),
        vec![b'a'; bytes],
        "{}",
        path.display()
    );
}

#[test]
fn headless_sweeper_journey_and_candidate_count() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    let git = GitShim::install(&prepared);
    let ticks = prepared.fixture.root.join("ticks.log");
    let mut lab = Lab::from(
        prepared
            .with_env("ARC_DOCKER_PATH", engine.executable.clone())
            .with_env("ARC_RETENTION_INTERVAL_MS", "3600000")
            .with_env("ARC_SWEEP_TICK_FILE", ticks.clone()),
    );
    let home = lab.daemon.home.clone();

    // Before anything is registered or scanned: the read starts nothing.
    let empty = lab.daemon.json(&["sweep", "inventory"]);
    assert_eq!(empty["gc.candidates.count"], 0, "{empty}");
    assert_eq!(empty["scopes"][0]["state"], "unscanned", "{empty}");
    assert!(engine.calls().is_empty(), "{:?}", engine.calls());
    assert!(git.calls().is_empty(), "{:?}", git.calls());
    let scan_only = lab.daemon.json(&["switch", "get", "sweeper.scan_only"]);
    assert_eq!(scan_only["enabled"], false, "{scan_only}");

    // Project fixtures: stale build output and dependencies (the dependency
    // switch is OFF by default, so that candidate is scan-only), a recently
    // modified build tree, a candidate that will disappear and a non-Git
    // folder that is never a candidate.
    let app = repo(
        &home,
        &lab.path("app"),
        "target/\nnode_modules/\n",
        &["src/main.rs", "package-lock.json"],
    );
    write(&app.join("target/debug/big"), BIG);
    write(&app.join("node_modules/dep/index.js"), SMALL);
    age(&app, 91);
    age_git(&app, 91);
    let fresh = repo(&home, &lab.path("fresh"), "target/\n", &["src/lib.rs"]);
    write(&fresh.join("target/out"), SMALL);
    age_git(&fresh, 31);
    let gone = repo(&home, &lab.path("gone"), "target/\n", &["src/lib.rs"]);
    write(&gone.join("target/out"), SMALL);
    age(&gone, 31);
    age_git(&gone, 31);
    write(&lab.path("notes/target/out"), SMALL);
    age(&lab.path("notes"), 91);

    let work = lab.work.to_str().unwrap().to_owned();
    let added = lab.register(&lab.work);
    assert_eq!(added["changed"], true, "{added}");
    let roots = lab.daemon.json(&["sweep", "roots", "list"]);
    assert_eq!(roots["roots"].as_array().unwrap().len(), 1, "{roots}");
    assert_eq!(
        (&roots["roots"][0]["path"], &roots["roots"][0]["state"]),
        (&json!(work), &json!("active"))
    );
    let root_id = lab.sql("SELECT id FROM project_roots").trim().to_owned();

    // Docker fixtures: an unused image ARC first saw 31 days ago, stopped
    // containers, a protected one and two that change between scans.
    let old = image_id(1);
    let other = image_id(99);
    let (exited, vanishing, interrupted, kept) = (hex_id(20), hex_id(21), hex_id(22), hex_id(24));
    engine.image(&old, &["app:old"], 1000, &[]);
    engine.container(&exited, "exited", days_ago(31), &other, &[], &[], 10);
    engine.container(&vanishing, "exited", days_ago(35), &other, &[], &[], 20);
    engine.container(&interrupted, "exited", days_ago(50), &other, &[], &[], 30);
    engine.container(&kept, "exited", days_ago(40), &other, &[PROTECT], &[], 40);
    let database = lab.daemon.fixture.database.clone();
    seed(
        &database,
        &first_observed("docker_image", &old, days_ago(31)),
    );
    assert!(engine.calls().is_empty(), "{:?}", engine.calls());

    // First preview: `sweep scan`, both kinds. Registration and the reads
    // above ran no discovery; the preview asks Git about each repository.
    assert!(git.calls().is_empty(), "{:?}", git.calls());
    let (project, docker) = scan(&lab, &["sweep", "scan", "--json"]);
    for repository in [&app, &fresh, &gone] {
        assert!(git.calls_for(repository) > 0, "{:?}", git.calls());
    }
    assert_eq!(
        (&project["state"], &docker["state"]),
        (&json!("observed"), &json!("observed"))
    );
    assert_eq!(project["repositories"], 3, "{project}");
    assert_eq!(
        project["scopes"][0]["scope_id"],
        root_id.as_str(),
        "{project}"
    );
    assert_eq!(project["scopes"][0]["scope"], "~/work", "{project}");
    assert_eq!(figures(&project), (4, 1), "{project}");
    assert_eq!(figures(&docker), (6, 1), "{docker}");
    assert!(
        engine.destructive_calls().is_empty(),
        "{:?}",
        engine.calls()
    );
    engine.assert_no_unexpected_calls();
    assert_eq!(delete_starts(&lab), 0);

    // Between previews: a Project candidate is deleted by the user and its
    // ledger row is history; a container disappears; another container's
    // delete was interrupted (DELETING) and the engine now reports it with a
    // different creation time. A preview must leave that transaction as is.
    fs::remove_dir_all(gone.join("target")).unwrap();
    seed(
        &database,
        "UPDATE gc_operations SET state='VERIFIED',reclaimed_allocated_bytes=4096,ended_at=updated_at \
         WHERE ledger_kind='project' AND masked_path LIKE '%/gone/target';",
    );
    fs::remove_file(engine.state.join(format!("containers/{vanishing}.json"))).unwrap();
    let id = transaction(&lab, &interrupted)[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    seed(
        &database,
        &format!(
            "UPDATE gc_operations SET state='DELETING',started_at=updated_at WHERE id='{id}';"
        ),
    );
    engine.container(&interrupted, "exited", days_ago(60), &other, &[], &[], 30);
    let before = transaction(&lab, &interrupted);
    assert_eq!(before[0]["state"], "DELETING", "{before:?}");

    // Second preview: the SRS form `sweep run --scan-only`, without --now.
    let discovered = git.calls().len();
    let (project, docker) = scan(&lab, &["sweep", "run", "--scan-only", "--json"]);
    assert!(
        git.calls().len() > discovered,
        "the preview ran no discovery"
    );
    assert_eq!(figures(&project), (3, 1), "{project}");
    assert_eq!(figures(&docker), (4, 1), "{docker}");
    assert_eq!(
        transaction(&lab, &interrupted),
        before,
        "the interrupted delete moved"
    );
    assert!(
        engine.destructive_calls().is_empty(),
        "{:?}",
        engine.calls()
    );
    assert_eq!(delete_starts(&lab), 0);

    // The inventory lists exactly what the latest observations found.
    let members = expected(&[
        ("docker", "build cache", "ELIGIBLE", None),
        (
            "docker",
            &format!("container {}", short(&exited)),
            "ELIGIBLE",
            None,
        ),
        (
            "docker",
            &format!("container {}", short(&kept)),
            "DISCOVERED",
            Some("protected label"),
        ),
        (
            "docker",
            &format!("image {}", short(&old)),
            "ELIGIBLE",
            None,
        ),
        ("project", "~/work/app/node_modules", "ELIGIBLE", None),
        ("project", "~/work/app/target", "ELIGIBLE", None),
        (
            "project",
            "~/work/fresh/target",
            "DISCOVERED",
            Some("recently modified"),
        ),
    ]);
    let calls = engine.calls().len();
    let discovered = git.calls().len();
    let audits = count(&lab, "SELECT count(*) FROM audit_events");
    let inventory = lab.daemon.json(&["sweep", "inventory"]);
    assert_eq!(
        inventory["gc.candidates.count"],
        members.len(),
        "{inventory}"
    );
    assert_eq!(identities(&inventory["entries"]), members, "{inventory}");
    let sum: u64 = [&project, &docker]
        .iter()
        .map(|r| r["candidates"].as_u64().unwrap())
        .sum();
    assert_eq!(sum, members.len() as u64);
    for entry in inventory["entries"].as_array().unwrap() {
        let scope = if entry["kind"] == "docker" {
            "docker"
        } else {
            root_id.as_str()
        };
        assert_eq!(entry["scope_id"], scope, "{entry}");
    }
    let limited = lab.daemon.json(&["sweep", "inventory", "--limit", "2"]);
    assert_eq!(limited["gc.candidates.count"], members.len(), "{limited}");
    assert_eq!(
        limited["entries"].as_array().unwrap()[..],
        inventory["entries"].as_array().unwrap()[..2]
    );
    let projects = lab
        .daemon
        .json(&["sweep", "inventory", "--kind", "project", "--limit", "1"]);
    assert_eq!(projects["gc.candidates.count"], 3, "{projects}");
    let text = lab.ok(&["sweep", "inventory"]);
    assert!(text.contains("Showing 7 of 7 candidates."), "{text}");
    assert!(text.contains("protected: recently modified"), "{text}");
    assert_eq!(
        engine.calls().len(),
        calls,
        "an inventory read called Docker"
    );
    assert_eq!(
        git.calls().len(),
        discovered,
        "an inventory read ran Project discovery: {:?}",
        git.calls()
    );
    assert_eq!(
        count(&lab, "SELECT count(*) FROM audit_events"),
        audits,
        "an inventory read recorded"
    );

    // The existing switch paths: with the Governor paused a preview skips
    // both kinds and the retained observations stay counted.
    lab.ok(&["daemon", "pause"]);
    let discovered = git.calls().len();
    let (project, docker) = scan(&lab, &["sweep", "scan", "--json"]);
    assert_eq!(
        (&project["state"], &project["reason"]),
        (&json!("skipped"), &json!("governor off"))
    );
    assert_eq!(
        (&docker["state"], &docker["reason"]),
        (&json!("skipped"), &json!("governor off"))
    );
    let paused = lab.daemon.json(&["sweep", "inventory"]);
    assert_eq!(paused["gc.candidates.count"], members.len(), "{paused}");
    assert_eq!(paused["scopes"][1]["state"], "skipped", "{paused}");
    assert_eq!(git.calls().len(), discovered, "a skipped preview walked");
    lab.ok(&["daemon", "resume"]);
    let human = lab.ok(&["sweep", "run", "--scan-only", "--kind", "project"]);
    assert!(
        human.starts_with("project scan: scanned · 3 candidates, 1 protected"),
        "{human}"
    );
    assert!(
        human.contains("nothing deleted") && human.contains("arcctl sweep run --now"),
        "{human}"
    );
    assert_eq!(
        lab.daemon.json(&["switch", "get", "sweeper.scan_only"]),
        scan_only
    );

    // Nothing was removed, sent to Docker or started as a delete.
    survives(&app.join("target/debug/big"), BIG);
    survives(&app.join("node_modules/dep/index.js"), SMALL);
    survives(&fresh.join("target/out"), SMALL);
    survives(&lab.path("notes/target/out"), SMALL);
    for id in [&exited, &interrupted, &kept] {
        assert!(engine.exists("containers", id), "{id}");
    }
    assert!(engine.exists("images", &old));
    assert!(
        engine.destructive_calls().is_empty(),
        "{:?}",
        engine.calls()
    );
    assert_eq!(delete_starts(&lab), 0);
    assert_eq!(transaction(&lab, &interrupted), before);

    // An explicitly permitted sweep deletes the eligible candidates.
    let swept = lines(&lab.daemon.arcctl(&["sweep", "run", "--now", "--json"]));
    assert_eq!(swept[0]["result"]["deleted"], 1, "{swept:?}");
    assert!(!exists(&app.join("target")));
    survives(&app.join("node_modules/dep/index.js"), SMALL);
    survives(&fresh.join("target/out"), SMALL);
    let mut destructive = engine.destructive_calls();
    destructive.sort();
    let mut wanted = vec![
        format!("rm {exited}"),
        format!("rm {interrupted}"),
        format!("rmi {old}"),
        PRUNE_CALL.to_owned(),
    ];
    wanted.sort();
    assert_eq!(destructive, wanted, "{swept:?}");
    assert!(engine.exists("containers", &kept));
    assert_eq!(delete_starts(&lab), 5);

    // A fresh preview finds only what is left; history is not counted.
    let (project, docker) = scan(&lab, &["sweep", "scan", "--json"]);
    assert_eq!((figures(&project), figures(&docker)), ((2, 1), (2, 1)));
    let after = lab.daemon.json(&["sweep", "inventory"]);
    assert_eq!(after["gc.candidates.count"], 4, "{after}");
    let history = lab.daemon.json(&["sweep", "history", "--limit", "200"]);
    let verified = history["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["state"] == "VERIFIED")
        .count();
    assert!(verified >= 5, "{history}");
    assert!(!ticks.exists(), "a cadence tick ran during the journey");
    lab.daemon.stop();
}
