//! Published observations stay coherent when a preview cannot finish,
//! through built `arcctl` and a real resident daemon:
//! - a failed Git candidate lookup keeps the root's last good observation
//!   and reports the attempt as unavailable;
//! - removing an earlier root while a later root is being scanned (observed
//!   barrier in the Git shim) leaves the remaining scopes coherent;
//! - a closed switch skips the Docker preview before any engine call, even
//!   when the compatibility check would fail.
//!
//! The retention schedule's first tick is an hour away and its tick file must
//! stay absent, so only the CLI requests below scan.
use crate::{
    coordination,
    git_shim::GitShim,
    lab::{age, age_git, repo, write, Lab},
    stub::{now_ms, Engine},
    sweep_daemon::SweepDaemon,
};
use serde_json::{json, Value};
use std::path::Path;

const HOUR_MS: &str = "3600000";

fn project_scan(lab: &Lab) -> Value {
    lab.daemon.json(&["sweep", "scan", "--kind", "project"])["result"].clone()
}

/// `(scope_id, state, reason, candidates)` of each scope, in reply order.
fn scopes(result: &Value) -> Vec<(String, String, Option<String>, u64)> {
    result["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["scope_id"].as_str().unwrap().to_owned(),
                s["state"].as_str().unwrap().to_owned(),
                s.get("reason").map(|r| r.as_str().unwrap().to_owned()),
                s["candidates"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn masked_paths(inventory: &Value) -> Vec<String> {
    inventory["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["masked_path"].as_str().unwrap().to_owned())
        .collect()
}

/// A stale repository with one ignored build-output candidate.
fn stale(home: &Path, path: &Path) -> std::path::PathBuf {
    let repository = repo(home, path, "target/\n", &["src/lib.rs"]);
    write(&repository.join("target/out"), 4096);
    age(&repository, 91);
    age_git(&repository, 91);
    repository
}

fn root_id(lab: &Lab, path: &Path) -> String {
    lab.sql(&format!(
        "SELECT id FROM project_roots WHERE canonical_path='{}'",
        path.display()
    ))
    .trim()
    .to_owned()
}

#[test]
fn a_failed_git_lookup_or_a_root_removed_mid_scan_keeps_observations_coherent() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    let git = GitShim::install(&prepared);
    let ticks = prepared.fixture.root.join("ticks.log");
    let lab = Lab::from(
        prepared
            .with_env("ARC_RETENTION_INTERVAL_MS", HOUR_MS)
            .with_env("ARC_SWEEP_TICK_FILE", ticks.clone()),
    );
    let home = lab.daemon.home.clone();
    let early_repo = stale(&home, &lab.other.join("lib"));
    let late_repo = stale(&home, &lab.path("app"));

    // `other` is registered (and therefore scanned) before `work`.
    lab.register(&lab.other);
    let early = root_id(&lab, &lab.other);
    let registered: u64 = lab
        .sql(&format!(
            "SELECT registered_at FROM project_roots WHERE id='{early}'"
        ))
        .trim()
        .parse()
        .unwrap();
    lab.wait_for("a later registration time", || now_ms() > registered);
    lab.register(&lab.work);
    let late = root_id(&lab, &lab.work);
    let order = lab.sql("SELECT id FROM project_roots ORDER BY registered_at,id");
    assert_eq!(order, format!("{early}\n{late}\n"));
    let mut both = [early.clone(), late.clone()];
    both.sort();

    // A good observation of both roots.
    let first = project_scan(&lab);
    assert_eq!(first["state"], "observed", "{first}");
    let observed: Vec<_> = both
        .iter()
        .map(|id| (id.clone(), "observed".into(), None, 1))
        .collect();
    assert_eq!(scopes(&first), observed, "{first}");
    let good = lab.daemon.json(&["sweep", "inventory"]);
    assert_eq!(good["gc.candidates.count"], 2, "{good}");

    // Every Git lookup in `work`'s repository fails: the walk completes but
    // that discovery does not, so `work` keeps its last observation.
    git.fail(Some(&late_repo));
    let failed_before = git.calls_for(&late_repo);
    let partial = project_scan(&lab);
    assert!(
        git.calls_for(&late_repo) > failed_before,
        "{:?}",
        git.calls()
    );
    git.fail(None);
    let mut expected: Vec<_> = both
        .iter()
        .map(|id| {
            let failed = *id == late;
            let state = if failed { "unavailable" } else { "observed" };
            let reason = failed.then(|| "git lookup failed".to_owned());
            // A scan reply reports the retained figures of a failed scope.
            (id.clone(), state.to_owned(), reason, 1)
        })
        .collect();
    assert_eq!(scopes(&partial), expected, "{partial}");
    assert_eq!(partial["candidates"], 1, "only new observations: {partial}");
    let retained = lab.daemon.json(&["sweep", "inventory"]);
    assert_eq!(retained["gc.candidates.count"], 2, "{retained}");
    assert_eq!(masked_paths(&retained), masked_paths(&good), "{retained}");
    let scope = |inventory: &Value, id: &str| {
        inventory["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["scope_id"] == id)
            .cloned()
            .unwrap()
    };
    let late_scope = scope(&retained, &late);
    assert_eq!(
        (&late_scope["state"], &late_scope["reason"]),
        (&json!("unavailable"), &json!("git lookup failed")),
        "{retained}"
    );
    assert_eq!(late_scope["candidates"], 1, "{retained}");

    // Hold `work`'s lookups at the barrier while a preview runs, remove the
    // earlier root, then release: the reply covers the remaining root only.
    git.hold(&late_repo);
    std::thread::scope(|threads| {
        let preview = threads.spawn(|| project_scan(&lab));
        git.wait_held();
        let removed = lab
            .daemon
            .json(&["sweep", "roots", "remove", lab.other.to_str().unwrap()]);
        assert_eq!(removed["changed"], true, "{removed}");
        git.release();
        let result = preview.join().unwrap();
        expected = vec![(late.clone(), "observed".into(), None, 1)];
        assert_eq!(scopes(&result), expected, "{result}");
        assert_eq!(
            (&result["state"], &result["candidates"]),
            (&json!("observed"), &json!(1)),
            "{result}"
        );
        assert_eq!(result["omitted_scopes"]["count"], 0, "{result}");
    });
    let remaining = lab.daemon.json(&["sweep", "inventory"]);
    assert_eq!(remaining["gc.candidates.count"], 1, "{remaining}");
    assert_eq!(
        remaining["scopes"].as_array().unwrap().len(),
        2,
        "{remaining}"
    );
    assert_eq!(scope(&remaining, &late)["state"], "observed", "{remaining}");
    assert_eq!(
        masked_paths(&remaining),
        ["~/work/app/target"],
        "{remaining}"
    );
    assert!(early_repo.join("target/out").exists());
    assert!(late_repo.join("target/out").exists());
    assert!(!ticks.exists(), "a cadence tick ran");
}

#[test]
fn a_closed_switch_skips_the_docker_preview_before_any_engine_call() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    // The compatibility check would fail and report the engine unavailable.
    engine.version_error(Some("Cannot connect to the Docker daemon"));
    let ticks = prepared.fixture.root.join("ticks.log");
    let lab = Lab::from(
        prepared
            .with_env("ARC_DOCKER_PATH", engine.executable.clone())
            .with_env("ARC_RETENTION_INTERVAL_MS", HOUR_MS)
            .with_env("ARC_SWEEP_TICK_FILE", ticks.clone()),
    );
    let docker_scan = || lab.daemon.json(&["sweep", "scan", "--kind", "docker"])["result"].clone();
    let state = |result: &Value| (result["state"].clone(), result["reason"].clone());
    lab.set_switch("sweeper.docker", true);
    let calls = engine.calls().len();

    lab.ok(&["daemon", "pause"]);
    let paused = docker_scan();
    assert_eq!(state(&paused), (json!("skipped"), json!("governor off")));
    lab.ok(&["daemon", "resume"]);
    lab.set_switch("sweeper.enabled", false);
    let sweeper_off = docker_scan();
    assert_eq!(
        state(&sweeper_off),
        (json!("skipped"), json!("sweeper off"))
    );
    lab.set_switch("sweeper.enabled", true);
    lab.set_switch("sweeper.docker", false);
    let docker_off = docker_scan();
    assert_eq!(
        state(&docker_off),
        (
            json!("skipped"),
            json!(arc_ipc::sweep::docker::GATE_SWITCH_OFF)
        ),
        "{docker_off}"
    );
    assert_eq!(
        engine.calls().len(),
        calls,
        "a closed switch ran Docker: {:?}",
        engine.calls()
    );

    // With every gate open the same preview does run the check and reports
    // the failure, so the zero-call assertion above can fail.
    lab.set_switch("sweeper.docker", true);
    let open = docker_scan();
    assert_eq!(open["state"], "unavailable", "{open}");
    assert!(engine.calls().len() > calls, "{:?}", engine.calls());
    assert!(
        engine.destructive_calls().is_empty(),
        "{:?}",
        engine.calls()
    );
    assert!(!ticks.exists(), "a cadence tick ran");
}
