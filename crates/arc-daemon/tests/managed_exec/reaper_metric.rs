//! MET-020 `gc.process.terminated` through the built CLI and the Reaper
//! fixture daemon (metrics lane).
//!
//! - `reaper_metric_seam_a_signal_and_its_confirmed_exit_are_distinct_persisted_decisions`
//!   (contract seam): the persisted distinction the metric is derived from.
//! - `confirmed_orphan_termination_metric_survives_restart` (MET-020 item 1):
//!   `arcctl sweep metrics --json` against the real daemon route stays zero
//!   for a protected child and for an accepted signal without a recorded
//!   exit, moves by exactly one after the confirming pass, and keeps that
//!   value across repeated passes and a restart on the same database.
//!
//! Runtime budget: `managed_exec` serializes its daemon fixtures on the
//! per-user `support::serial()` lock, so a test adds only the time it holds
//! that lock to the binary's critical path. In prewarmed full runs the MET-020
//! test holds it for about 0.34 s; the rest of libtest's reported duration
//! (about 2 s) is queueing for the lock behind other tests.
use super::{
    cli, protocol,
    reaper_fixture::{isolate, orphanable, running, until, Reaper, SESSION_GRACE_MS},
    runtime, support,
};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_ipc::jobs::{JobId, JobSnapshot, Outcome};
use std::{
    fs,
    io::Write,
    os::unix::net::{UnixListener, UnixStream},
    process::{Command, Stdio},
    time::Duration,
};

/// When the fixture observes the ended owner session, on the Reaper clock.
const ENDED: u64 = 20_000_000;

fn confirmed(reaper: &Reaper, job: &JobId) -> usize {
    reaper
        .decisions(job)
        .iter()
        .filter(|(state, reason, _)| state == "RECLAIMED" && reason == "TERMINATION_CONFIRMED")
        .count()
}

fn pass_at(reaper: &mut Reaper, now: u64) {
    reaper.clock(now);
    reaper.pass();
}

#[test]
fn reaper_metric_seam_a_signal_and_its_confirmed_exit_are_distinct_persisted_decisions() {
    let _serial = support::serial();
    let mut reaper = Reaper::start();
    let (mut launcher, gate, job) = orphanable(&reaper, "echo");
    let id = &job.job_id;
    drop(launcher.child.stdin.take());
    cli::wait(&mut launcher.child);
    pass_at(&mut reaper, ENDED);
    let requested = ENDED + SESSION_GRACE_MS;
    pass_at(&mut reaper, requested);
    // The accepted request is persisted as a claim, never as a reclaim.
    let last = reaper
        .decisions(id)
        .pop()
        .map(|(state, reason, _)| (state, reason));
    assert_eq!(
        last,
        Some(("TERMINATING".to_owned(), "SIGTERM_REQUESTED".to_owned()))
    );
    assert_eq!(confirmed(&reaper, id), 0);
    // Only the wrapper's consuming wait records the outcome, and only the
    // next pass confirms it: once, and never again on a repeated pass.
    until("outcome from the wrapper's consuming wait", || {
        protocol::status(&reaper.f, id).outcome
    });
    drop(gate);
    pass_at(&mut reaper, requested + 1);
    assert_eq!(confirmed(&reaper, id), 1);
    pass_at(&mut reaper, requested + 2);
    assert_eq!(confirmed(&reaper, id), 1);
    assert_eq!(
        reaper.resource(id),
        Some(("PROVEN".to_owned(), "RECLAIMED".to_owned()))
    );
    reaper.stop();
}

/// `arcctl sweep metrics --json` through the built CLI and the daemon socket,
/// in a cleared environment: the exact typed object, or the failed run.
fn metric_output(reaper: &Reaper, json: bool) -> std::process::Output {
    let home = reaper.f.root.join("metric-home");
    fs::create_dir_all(&home).unwrap();
    let mut command = Command::new(cli::binary("arcctl"));
    command
        .env_clear()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("PATH", "/usr/bin:/bin")
        .env(arc_core::ARC_SOCKET_PATH, &reaper.f.socket)
        .args(["sweep", "metrics"]);
    if json {
        command.arg("--json");
    }
    runtime::instrumentation::forward(&mut command);
    runtime::child_watchdog::output(&mut command, "arcctl sweep metrics").unwrap()
}

fn terminated(reaper: &Reaper) -> u64 {
    let output = metric_output(reaper, true);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let object = value.as_object().expect("a JSON object");
    assert_eq!(object.len(), 1, "{value}");
    object["gc.process.terminated"]
        .as_u64()
        .expect("an unsigned count")
}

/// [`orphanable`] with its own control socket and home, so a second
/// registered child can share the fixture: (launcher, control, running job).
fn second_orphan(reaper: &Reaper, mode: &str) -> (runtime::OwnedChild, UnixStream, JobSnapshot) {
    let home = reaper.f.root.join("protected-home");
    fs::create_dir(&home).unwrap();
    let control = reaper.f.root.join("protected-child.sock");
    let listener = UnixListener::bind(&control).unwrap();
    let mut launcher = Command::new("/bin/sh");
    isolate(&mut launcher, &reaper.f, &control, &home);
    launcher
        .env("ARC_FIXTURE_MODE", mode)
        .args([
            "-c",
            r#""$0" exec -- "$1" </dev/null >/dev/null 2>&1 & read _"#,
        ])
        .arg(cli::binary("arcctl"))
        .arg(cli::binary("arc-exec-fixture"))
        .stdin(Stdio::piped());
    let launcher = runtime::OwnedChild::new(launcher.spawn().unwrap());
    let (gate, message) = cli::accept(&listener);
    let child: ProcessIdentity = serde_json::from_value(message["identity"].clone()).unwrap();
    let job = running(&reaper.f, &child);
    until("verified registration", || {
        (reaper.resource(&job.job_id)? == ("PROVEN".to_owned(), "TRACKED".to_owned())).then_some(())
    });
    (launcher, gate, job)
}

/// Mark the registered resource protected, as a policy would write it.
fn protect(reaper: &Reaper, job: &JobId) {
    let database = reaper.database();
    database.busy_timeout(Duration::from_secs(60)).unwrap();
    let changed = database
        .execute(
            "UPDATE resource_objects SET protected=1 WHERE id=?1",
            [format!("process:{}", job.as_str())],
        )
        .unwrap();
    assert_eq!(changed, 1);
}

/// Restart the fixture daemon on the same database: no capability survives.
fn restart(reaper: &mut Reaper) {
    reaper.daemon.stop(libc::SIGTERM);
    let root = &reaper.f.root;
    fs::rename(root.join("runtime.json"), root.join("prior-runtime.json")).unwrap();
    // The restarted daemon runs no pass until this test requests the next one.
    fs::remove_file(reaper.control.join("pass")).unwrap();
    let mut command = reaper.f.isolated_command("test");
    command
        .env("ARC_REAPER", "process")
        .arg("--fixture-control")
        .arg(&reaper.control);
    reaper.daemon = runtime::OwnedChild::new(command.spawn().unwrap());
    let Reaper { f, daemon, .. } = reaper;
    f.wait_for(daemon, "Sweeper off. Process Reaper on.");
}

fn states(reaper: &Reaper, job: &JobId) -> Vec<(String, String)> {
    reaper
        .decisions(job)
        .into_iter()
        .map(|(state, reason, _)| (state, reason))
        .collect()
}

fn pair(state: &str, reason: &str) -> (String, String) {
    (state.to_owned(), reason.to_owned())
}

#[test]
fn confirmed_orphan_termination_metric_survives_restart() {
    let _serial = support::serial();
    let mut reaper = Reaper::start();
    let alive = IdentityStatus::VerifiedMatch;
    // A protected orphan and an eligible one; both ignore SIGTERM, so the
    // eligible child's exit is held until this test releases it.
    let (mut held_launcher, mut held_gate, held) = second_orphan(&reaper, "ignored-term");
    protect(&reaper, &held.job_id);
    let (mut launcher, mut gate, job) = orphanable(&reaper, "ignored-term");
    let (held_id, id) = (&held.job_id, &job.job_id);
    for launcher in [&mut held_launcher, &mut launcher] {
        drop(launcher.child.stdin.take());
        cli::wait(&mut launcher.child);
    }
    pass_at(&mut reaper, ENDED);
    let baseline = terminated(&reaper);
    assert_eq!(baseline, 0);

    // The protected decision is recorded and adds nothing.
    let requested = ENDED + SESSION_GRACE_MS;
    pass_at(&mut reaper, requested);
    assert_eq!(
        states(&reaper, held_id).last(),
        Some(&pair("BLOCKED", "PROTECTED"))
    );
    // The accepted request for the eligible orphan is the last decision (no
    // refusal followed it), and the wrapper has recorded no exit yet.
    assert_eq!(
        states(&reaper, id).last(),
        Some(&pair("TERMINATING", "SIGTERM_REQUESTED"))
    );
    assert_eq!(protocol::status(&reaper.f, id).outcome, None);
    assert_eq!(probe_live(job.child.as_ref().unwrap()), alive);
    assert_eq!(terminated(&reaper), baseline);
    // A pass inside the termination grace period confirms nothing.
    pass_at(&mut reaper, requested + 1);
    assert_eq!(protocol::status(&reaper.f, id).outcome, None);
    assert_eq!(terminated(&reaper), baseline);

    // Release the child; only the wrapper's consuming wait records its exit.
    gate.write_all(b"x").unwrap();
    let recorded = until("outcome from the wrapper's consuming wait", || {
        protocol::status(&reaper.f, id).outcome
    });
    assert_eq!(recorded, Outcome::Exited { code: 17 });
    assert_eq!(
        terminated(&reaper),
        baseline,
        "an outcome is not a confirmation"
    );
    // The next pass confirms it: exactly one more.
    pass_at(&mut reaper, requested + 2);
    assert_eq!(
        states(&reaper, id).last(),
        Some(&pair("RECLAIMED", "TERMINATION_CONFIRMED"))
    );
    assert_eq!(confirmed(&reaper, id), 1);
    assert_eq!(terminated(&reaper), baseline + 1);

    // Repeated passes and a restart on the same database keep the count.
    for now in [requested + 3, requested + 4] {
        pass_at(&mut reaper, now);
        assert_eq!(terminated(&reaper), baseline + 1);
    }
    restart(&mut reaper);
    assert_eq!(terminated(&reaper), baseline + 1);
    pass_at(&mut reaper, requested + 5);
    assert_eq!(terminated(&reaper), baseline + 1);
    let text = metric_output(&reaper, false);
    assert!(text.status.success(), "{text:?}");
    assert_eq!(
        String::from_utf8_lossy(&text.stdout),
        "gc.process.terminated: 1 confirmed orphan terminations\n"
    );

    // The protected child was never signalled; when it exits by its own code,
    // it still adds nothing.
    assert_eq!(probe_live(held.child.as_ref().unwrap()), alive);
    let held_rows = states(&reaper, held_id);
    assert!(
        held_rows.iter().all(|(state, _)| state != "TERMINATING"),
        "{held_rows:?}"
    );
    held_gate.write_all(b"x").unwrap();
    let held_outcome = until("protected child's recorded exit", || {
        protocol::status(&reaper.f, held_id).outcome
    });
    assert_eq!(held_outcome, Outcome::Exited { code: 17 });
    pass_at(&mut reaper, requested + 6);
    assert_eq!(confirmed(&reaper, held_id), 0);
    assert_eq!(terminated(&reaper), baseline + 1);

    // A failed read is a visible error, never a zero count.
    let database = reaper.database();
    database.busy_timeout(Duration::from_secs(60)).unwrap();
    database
        .execute_batch("ALTER TABLE gc_operations RENAME TO gc_operations_hidden")
        .unwrap();
    let failed = metric_output(&reaper, true);
    assert_eq!(failed.status.code(), Some(1), "{failed:?}");
    assert!(failed.stdout.is_empty(), "{failed:?}");
    assert_eq!(
        String::from_utf8_lossy(&failed.stderr),
        "SWEEP_UNAVAILABLE\n"
    );
    database
        .execute_batch("ALTER TABLE gc_operations_hidden RENAME TO gc_operations")
        .unwrap();
    assert_eq!(terminated(&reaper), baseline + 1);
    reaper.stop();
}
