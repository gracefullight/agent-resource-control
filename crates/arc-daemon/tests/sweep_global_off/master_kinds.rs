//! §7.3 L624 and the `governor.enabled` master row (closing lists: §7.3
//! L624 items 1-4, `governor.enabled` items 1 and 3, §15.5 master item 2)
//! and S4 for both Lane C switches: for each kind SAFE-013 did not cover,
//! the Governor master switch committed OFF (and read back) before a pass,
//! with every writable `sweeper.*` switch ON, scan-only OFF and an eligible
//! fixture present, starts nothing destructive: no file deleted, no signal
//! sent, no container removed and no ledger row entering DELETING (no
//! `gc.delete.started`). Committing ON lets the next pass delete the same
//! object, and that pass records one cleanup summary of its kind
//! (`notifications.cleanup` ON).
//!
//! Fixtures are the arc-cli sweep labs, reused by path. The browser,
//! process, conversation and container-artifact kinds share one daemon: the
//! conversation lab owns it (it installs the Claude hook), the docker stub
//! is on its PATH and named by `ARC_DOCKER_PATH`, and the process and
//! browser labs are views over it (`SweepDaemon::view`), as in the arc-cli
//! aggregate safety suite. The cache rig brings its own daemon (its build
//! stub). One sweep clock file serves every lab: fixtures are made at shift
//! 0, then the conversation lab's `expire` moves it 15 days ahead, past the
//! orphan's grace and the record's TTL. The daemon's startup Docker pass
//! (first retention tick) is awaited first, and the next tick is 600 s away.
use super::{
    assert_held, assert_new_summary, delete_starts, master, set, summary_count, sweepers_on,
};
use crate::support;

/// Browser, process, conversation and container artifact (closing L624
/// items 1-4) on one daemon, with S4: a managed job of an open agent
/// session keeps running, unsignalled, through `notifications.cleanup` and
/// the master switch turned OFF, the OFF passes, both turned ON and the ON
/// passes (it is never a candidate). Then the `notifications.cleanup`
/// items 2-4 ([`super::cleanup_summaries::follow_their_switch`]).
#[cfg(target_os = "macos")]
#[test]
fn l624_master_off_holds_every_remaining_kind_and_cleanup_summaries_follow_their_switch() {
    use crate::{
        browser_lab::{self, assert_files, PROFILE_FILES},
        conversation_lab, docker_support, local_exec, process_lab,
        stub::{self, Engine},
        sweep_daemon::SweepDaemon,
    };
    let _serial = support::serial();
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    let prepared = prepared.with_env("ARC_DOCKER_PATH", engine.executable.clone());
    let root = prepared.fixture.root.clone();
    let lab = conversation_lab::Lab::with(prepared);
    let daemon = &lab.daemon;
    let procs = daemon.view(|daemon| process_lab::Lab {
        daemon,
        clock: root.join("clock-shift"),
        ticks: root.join("ticks"),
    });
    // The browser lab's stubs on the shared PATH, as `browser_lab::Lab::with`
    // installs them.
    let browsers = daemon.view(|daemon| {
        let stub = daemon.stub("chromium-stub", browser_lab::CHROMIUM_STUB);
        let personal_stub = daemon.stub("chrome-personal-stub", browser_lab::PERSONAL_STUB);
        std::fs::create_dir_all(daemon.home.join("agent")).unwrap();
        let home = std::fs::canonicalize(&daemon.home).unwrap();
        browser_lab::Lab {
            daemon,
            home,
            stub,
            personal_stub,
        }
    });

    // Fixtures at shift 0: an agent profile, a conversation record, the
    // running job and an orphan (inside its grace while the clock is at 0).
    // The ARC-created container with one volume follows the daemon's startup
    // Docker pass (the first retention tick, which would remove it at once);
    // the next tick is 600 s away, so no scheduled pass runs in the test.
    let profile = browsers.path("held-profile");
    browsers.browser(&[browser_lab::Lab::profile_arg(&profile)]);
    let session = "5d1c2b3a-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
    let transcript = conversation_lab::claude_transcript(session);
    let record = lab.transcript(session, transcript.as_bytes());
    lab.turn(session, &record);
    let job = procs.older_agent("running-job");
    let running = || super::count(daemon, "SELECT count(*) FROM jobs WHERE state='RUNNING'");
    process_lab::until("the job is recorded running", || {
        (running() >= 1).then_some(())
    });
    let jobs = running();
    let untouched = |label: &str| {
        assert!(
            job.burner.alive() && job.agent.alive(),
            "{label}: job terminated"
        );
        assert_eq!(job.log(), "", "{label}: job signalled");
        assert_eq!(running(), jobs, "{label}");
    };
    let orphan = procs.orphan("held-orphan", "graceful");
    let local = local_exec::local_engine(daemon);
    sweepers_on(daemon);
    docker_support::wait_first_pass(daemon, &engine);
    let (container, volume) = (stub::hex_id(1), stub::hex_id(2));
    engine.on_run(&container, "web", &[], &[(&volume, "2.5kB")], 4096, &[]);
    local_exec::exec(daemon, &local, true, &["docker", "run", "app:dev"]);
    let docker = || daemon.json(&["sweep", "run", "--now", "--kind", "docker"])["result"].clone();
    let (starts, summaries) = (delete_starts(daemon), summary_count(daemon));
    let skip = engine.destructive_calls().len();

    // Both Lane C switches OFF, committed and read back before the sweep
    // clock moves past the orphan's grace and the record's TTL, so even a
    // pass already under way can start nothing.
    set(daemon, "notifications.cleanup", false);
    untouched("notifications.cleanup OFF");
    master(daemon, false);
    untouched("governor.enabled OFF");
    lab.expire();
    for (kind, off) in [
        ("browser", browsers.run()),
        ("process", procs.run()),
        ("conversation", lab.run()),
        ("docker", docker()),
    ] {
        assert_held(daemon, &off, starts);
        assert_eq!(summary_count(daemon), summaries, "{kind}");
    }
    assert_files(&profile, &PROFILE_FILES);
    assert!(orphan.burner.alive(), "OFF terminated the orphan");
    assert_eq!(orphan.log(), "", "OFF signalled the orphan");
    assert!(procs.signals(&orphan.resource).is_empty());
    assert!(record.is_file(), "OFF deleted the record");
    assert_eq!(lab.removed(), 0);
    assert!(
        docker_support::destructive_since(&engine, skip).is_empty(),
        "OFF called the engine destructively"
    );
    assert!(engine.exists("containers", &container) && engine.exists("volumes", &volume));
    untouched("the passes while OFF");

    // Both ON: the next pass of each kind proceeds and records its summary.
    master(daemon, true);
    set(daemon, "notifications.cleanup", true);
    untouched("both ON again");
    browsers.deletes(1);
    assert!(!profile.exists());
    assert_new_summary(daemon, summaries, "browser", Some(1), "measured");
    let process = procs.run();
    assert_eq!(process["deleted"], 1, "only the orphan: {process}");
    process_lab::ended(&orphan.burner);
    assert_eq!(procs.signals(&orphan.resource), ["TERM"]);
    // A process reclaim is an estimate (resident bytes), labelled so.
    assert_new_summary(daemon, summaries + 1, "process", Some(1), "estimate");
    let reclaimed = super::cleanup_summaries::reclaimed_metric(&lab);
    let conversation = lab.run();
    assert_eq!(conversation["deleted"], 1, "{conversation}");
    assert!(!record.exists());
    let measured = super::cleanup_summaries::reclaimed_metric(&lab) - reclaimed;
    let newest = assert_new_summary(daemon, summaries + 2, "conversation", Some(1), "measured");
    let on = docker();
    let calls = docker_support::destructive_since(&engine, skip);
    for call in [
        format!("rm {container}"),
        format!("volume rm {volume}"),
        stub::PRUNE_CALL.to_owned(),
    ] {
        assert!(calls.contains(&call), "{call} not in {calls:?}: {on}");
    }
    assert!(!engine.exists("containers", &container));
    assert!(on["deleted"].as_u64() >= Some(1), "{on}");
    // Docker reclaims are the engine's estimates, labelled so; the count is
    // the pass's VERIFIED Docker ledger rows.
    assert_new_summary(daemon, summaries + 3, "docker", None, "estimate");
    untouched("the passes after ON");

    // `notifications.cleanup` items 2-4 on the same daemon.
    super::cleanup_summaries::follow_their_switch(&lab, summaries + 4, &newest, measured);
}

/// Cache (closing L624 item 3): a tracked build's `target` cache, inactive
/// for 40 days on the sweep clock, on the cache rig's own daemon (its build
/// stub creates the cache during the tracked run).
#[test]
fn l624_master_off_keeps_an_inactive_owned_cache_and_on_removes_it() {
    let _serial = support::serial();
    let rig = crate::cache_rig::Rig::start();
    let project = rig.folder("held-cache");
    rig.build(&project, &["target"]);
    rig.age_days(40);
    let target = project.join("target");
    let daemon = rig.daemon();
    sweepers_on(daemon);
    let (starts, summaries) = (delete_starts(daemon), summary_count(daemon));

    master(daemon, false);
    let off = rig.run();
    assert_held(daemon, &off, starts);
    assert!(target.is_dir(), "OFF deleted the cache");
    assert_eq!(rig.delete_order(), Vec::<String>::new());
    assert_eq!(summary_count(daemon), summaries);

    master(daemon, true);
    let on = rig.run();
    assert_eq!(on["deleted"], 1, "{on}");
    assert!(!crate::lab::exists(&target));
    assert_eq!(rig.entry(&target)["state"], "VERIFIED");
    assert_new_summary(daemon, summaries, "cache", Some(1), "measured");
}
