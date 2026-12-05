//! Lane C, the aggregate safety suite (NFR-008 item 1, G-06 item 1): one
//! temporary HOME and one real daemon with every `sweeper.*` switch ON and
//! scan-only OFF hold the protected objects of AT-SWP-02, 03, 06, 07, 09,
//! 13, 14, 16, 18, 20 and 21 next to an eligible decoy of each kind. Real
//! passes run through built `arcctl`; AT-SWP-09 waits at its barrier. The
//! fixtures are the existing sweep support modules, reused through
//! `#[path]`: the project lab owns the daemon and the process and browser
//! labs are views over it (`sweep_daemon::View`). Ages come from fixture
//! timestamps and the sweep clock seam, never from waiting.
#![cfg(unix)]
#[cfg(target_os = "macos")]
#[path = "sweep_browsers/lab.rs"]
mod browser_lab;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[allow(dead_code)]
#[path = "sweep_docker/support.rs"]
mod docker_support;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "sweep_project/lab.rs"]
mod lab;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[allow(dead_code)]
#[path = "sweep_processes/lab.rs"]
mod process_lab;
#[path = "sweep_telemetry/receiver.rs"]
mod receiver;
#[path = "sweep_worktrees/rig.rs"]
mod rig;
#[path = "sweep_docker/stub.rs"]
mod stub;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
#[path = "sweep_telemetry/support.rs"]
mod telemetry;

#[cfg(target_os = "macos")]
#[path = "sweep_safety_suite/browsers.rs"]
mod browsers;
#[path = "sweep_safety_suite/folders.rs"]
mod folders;
#[path = "sweep_safety_suite/ledger.rs"]
mod ledger;
#[path = "sweep_safety_suite/owned.rs"]
mod owned;
#[path = "sweep_safety_suite/suite.rs"]
mod suite;

use arc_ipc::governor::GovernorSwitchKey;
use sweep_daemon::SweepDaemon;

/// Contract seam on existing behaviour: every writable `sweeper.*` switch
/// is set ON through built `arcctl` and reads back committed ON.
/// `sweeper.project_roots` is derived from the registered folders and is
/// not written.
#[test]
fn seam_every_sweeper_switch_set_on_reads_back_committed() {
    let _serial = coordination::serial();
    let daemon = SweepDaemon::prepare().start();
    let keys: Vec<&str> = GovernorSwitchKey::SWEEP
        .into_iter()
        .filter(|key| *key != GovernorSwitchKey::SweeperProjectRoots)
        .map(GovernorSwitchKey::as_str)
        .filter(|key| key.starts_with("sweeper."))
        .collect();
    assert_eq!(keys.len(), 13, "{keys:?}");
    for key in &keys {
        let set = daemon.arcctl(&["switch", "set", key, "on"]);
        assert!(set.status.success(), "{key}: {set:?}");
    }
    for key in &keys {
        let read = daemon.json(&["switch", "get", key]);
        assert_eq!(read["key"], *key, "{read}");
        assert_eq!(read["enabled"], true, "{read}");
    }
}

/// NFR-008 item 1, G-06 item 1: the safety acceptances run together on one
/// daemon with every switch ON and scan-only OFF. Every protected object
/// survives byte for byte (trees) or by identity (processes, Docker
/// objects), every decoy is deleted, nothing is sent anywhere but the
/// loopback receiver (and nothing after OFF), and the wrong-deletion count
/// read from the `gc.delete.started` rows is zero. AT-SWP-20's named volume
/// is protected by its own switch at its default OFF; once that switch is
/// ON too, every pass runs again and `pgdata` becomes an eligible decoy.
#[test]
fn nfr_008_g_06_safety_acceptances_together_delete_only_their_decoys() {
    let _serial = coordination::serial();
    let started = std::time::Instant::now();
    let suite = suite::start();
    let database = suite.daemon().fixture.database.clone();
    let trees = folders::project_trees(&suite.rig.lab);
    // AT-SWP-21 first, so no later event can join its three.
    let at_off = suite.usage_statistics_off();
    suite.assert_switches(false);
    suite.remote_docker_context_is_never_swept();

    let mut kept = suite::Kept::default();
    let processes = owned::processes(&suite.procs);
    #[cfg(target_os = "macos")]
    let browsers = browsers::browsers(&suite.browsers, &mut kept);
    let worktrees = owned::worktrees(&suite.rig, &mut kept);
    let projects = folders::projects(&suite.rig.lab, trees, &mut kept);
    let volumes = folders::volumes(&suite);
    suite.procs.shift(process_lab::PAST_GRACE_MS);
    processes.misidentify(&suite.procs);

    // Every switch ON except the named-volume switch AT-SWP-20 fixes OFF.
    processes.pass(&suite.procs);
    #[cfg(target_os = "macos")]
    browsers.pass(&suite.browsers);
    worktrees.pass_through_path_swap(&suite.rig, &mut kept);
    projects.pass(&suite.rig.lab);
    volumes.pass_named_off(&suite);
    let mut protected = processes.protected();
    protected.extend(worktrees.protected(&suite.rig));
    protected.extend(projects.protected());
    #[cfg(target_os = "macos")]
    protected.extend(browsers.protected());
    let mut decoys = processes.decoys();
    decoys.extend(worktrees.decoys());
    decoys.extend(projects.decoys());
    #[cfg(target_os = "macos")]
    decoys.extend(browsers.decoys());
    let with = |list: &[ledger::Identity], more: Vec<ledger::Identity>| {
        let mut all = list.to_vec();
        all.extend(more);
        all
    };
    let (_, wrong) = ledger::count(
        &database,
        &with(&protected, volumes.protected(false)),
        &with(&decoys, volumes.decoys(false)),
    );
    assert!(wrong.is_empty(), "wrong deletions: {wrong:?}");

    // Every switch ON: every kind runs again and only `pgdata` goes.
    let on = suite
        .daemon()
        .arcctl(&["switch", "set", "sweeper.docker_named_volumes", "on"]);
    assert!(on.status.success(), "{on:?}");
    suite.assert_switches(true);
    let skip = suite.engine.destructive_calls().len();
    let results = suite.run_every_kind();
    for (kind, result) in &results {
        let deleted = u64::from(kind == "docker");
        assert_eq!(result["deleted"], deleted, "{kind}: {result}");
        assert!(result.get("gate").is_none(), "{kind}: {result}");
    }
    assert_eq!(results.len(), 7, "{results:?}");
    volumes.assert_named_on_pass(&suite, skip, &results["docker"]);

    kept.assert_unchanged();
    processes.assert_survived(&suite.procs);
    let names: Vec<String> = [
        "agent-profile",
        "shared-profile",
        "user-folder",
        "Google",
        "agent-decoy",
        "agent-d",
        "busy-cwd",
        "legacy",
        "pgdata",
        "shop_cache",
        "claude-cli",
    ]
    .map(str::to_owned)
    .to_vec();
    suite.assert_nothing_sent_after_off(at_off, &names);
    let (allowed, wrong) = ledger::count(
        &database,
        &with(&protected, volumes.protected(true)),
        &with(&decoys, volumes.decoys(true)),
    );
    println!(
        "safety suite: {} protected trees, {} deletions, {} wrong deletions, {:?}",
        kept.len(),
        allowed.len() + wrong.len(),
        wrong.len(),
        started.elapsed()
    );
    assert_eq!(wrong.len(), 0, "wrong deletions: {wrong:?}");
    #[cfg(target_os = "macos")]
    browsers.finish(&suite.browsers);
}
