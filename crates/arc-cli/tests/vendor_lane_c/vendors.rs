//! Pi and OpenCode through their installed generated files (VND-002 item 3,
//! VND-005 item 2, VND-009, AT-PLG-01 items 1-2, DEC-021 item 2, DEC-024
//! item 1). Each test installs with built `arcctl` into the fixture HOME or
//! project, loads the generated file through bun with a host that calls the
//! documented hook signature, and runs what the vendor would run against
//! the real daemon and the offline `cargo` stub.
use super::extension::{assert_no_raw_ids, deliver, hooks, keyed, tree, Kind, SESSION};
use crate::{
    coordination, instrumentation,
    vendor_lane_support::{assert_unchanged, eventually, existing_hook::event_key, Lane},
};
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn managed(command: &str, kind: Kind) {
    assert!(command.contains(" hook-exec --arc-event "), "{command}");
    assert!(
        command.contains(&format!(" --arc-vendor {} ", kind.id())),
        "{command}"
    );
    assert!(command.ends_with(" -- cargo build"), "{command}");
    assert_eq!(command.matches(" hook-exec ").count(), 1, "{command}");
}

/// (a), (b): the rewritten command waits on a held Build permit, then runs
/// exactly once with the direct run's argv, cwd, environment, streams and
/// exit status; a redelivered tool call names the same event and its run is
/// recorded on the same job; another tool call is another event.
fn managed_command_waits_and_a_redelivery_joins_the_same_job(kind: Kind) {
    let _serial = coordination::serial();
    let lane = Lane::start();
    let install = hooks(&lane, "install", kind, false, &[]);
    assert!(install.status.success(), "{install:?}");
    let file = kind.user_file(&lane);
    let expected = lane.direct("cargo build");
    assert_eq!(lane.stub.count(), 1);

    let delivered = deliver(&lane, kind, &[&file], "cargo build", &[0, 0, 1]);
    assert!(delivered.stderr.is_empty(), "{delivered:?}");
    let [first, again, other] = &delivered.commands[..] else {
        panic!("{delivered:?}")
    };
    managed(first, kind);
    assert_eq!(
        event_key(again),
        event_key(first),
        "one tool call, one event"
    );
    assert_ne!(event_key(other), event_key(first), "another tool call");
    assert_eq!(lane.stub.count(), 1, "the hook itself ran nothing");

    let holder = lane.hold_build_permit();
    let mut run = lane.spawn(&lane.project, first, &[]);
    eventually("the managed build queues behind the holder", || {
        lane.queued() == 1
    });
    assert_eq!(lane.stub.count(), 1, "the managed build waits");
    holder.release();
    let status = run.wait("managed build");
    assert_eq!(lane.stub.count(), 2, "exactly one start");
    let ran = lane.stub.last(run.stdout(), run.stderr(), status.code());
    assert!(assert_unchanged(ran, &expected), "it waited in the queue");
    let (jobs, duplicates) = keyed(&lane);
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    assert!(duplicates.is_empty(), "{duplicates:?}");

    // The redelivery's run is attributed to the existing job.
    let mut duplicate = lane.spawn(&lane.project, again, &[]);
    let status = duplicate.wait("redelivered build");
    assert_eq!(status.code(), Some(7));
    assert_eq!(keyed(&lane), (jobs.clone(), jobs));
    if matches!(kind, Kind::Pi) {
        assert_no_raw_ids(
            &lane,
            &[SESSION, "lane-c-private-tool-0", "lane-c-private-tool-1"],
        );
    }
}

#[test]
fn pi_managed_command_waits_on_a_held_permit_and_a_redelivered_tool_call_joins_the_same_job() {
    managed_command_waits_and_a_redelivery_joins_the_same_job(Kind::Pi);
}

#[test]
fn opencode_managed_command_waits_on_a_held_permit_and_a_redelivered_event_joins_the_same_job() {
    managed_command_waits_and_a_redelivery_joins_the_same_job(Kind::Opencode);
}

/// The vendor's entry in `arcctl plugins health --json [--project <p>]`.
fn health(lane: &Lane, kind: Kind, project: Option<&Path>) -> Value {
    let mut args = vec!["plugins", "health", "--json"];
    if let Some(project) = project {
        args.extend(["--project", project.to_str().unwrap()]);
    }
    let output = lane.arcctl_ok(&args);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    report["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["vendor"] == kind.id())
        .unwrap()
        .clone()
}

/// The `Undo:` command an install notice printed, checked to precede the
/// result line (the notice appears before the first write).
fn undo_line(stderr: &[u8], kind: Kind) -> String {
    let text = String::from_utf8(stderr.to_vec()).unwrap();
    let notice = text
        .find(&format!("ARC hook install notice for {}", kind.display()))
        .unwrap_or_else(|| panic!("{text}"));
    let installed = text
        .find(&format!("Installed the ARC hook for {}", kind.display()))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(notice < installed, "{text}");
    assert!(
        text.contains(&format!(
            "Runs on each tool call: '{}' hooks run {}",
            env!("CARGO_BIN_EXE_arcctl"),
            kind.id()
        )),
        "{text}"
    );
    assert!(text.contains(&format!("Pause: arcctl plugins disable {}", kind.id())));
    text.lines()
        .find_map(|line| line.strip_prefix("Undo: "))
        .unwrap()
        .to_owned()
}

/// (c), (e), (f): notice and dry run, install in both scopes beside the
/// user's own files, health in both, both scopes loaded together rewrite
/// once, the printed Undo commands run verbatim restore every byte and
/// directory, and a user's file at ARC's path is never replaced.
fn install_round_trip_in_both_scopes(kind: Kind) {
    let _serial = coordination::serial();
    let lane = Lane::start();
    let (user, workspace) = (kind.user_file(&lane), kind.workspace_file(&lane));
    let directory = user.parent().unwrap();
    fs::create_dir_all(directory).unwrap();
    fs::write(
        directory.join("user-own.ts"),
        "export default function () {}\n",
    )
    .unwrap();
    let settings = match kind {
        Kind::Pi => lane.home().join(".pi/agent/settings.json"),
        Kind::Opencode => lane.home().join(".config/opencode/opencode.json"),
    };
    fs::write(&settings, "{ \"theme\" :\"dark\",\n\"z\":1.50 }").unwrap();
    let roots = kind.roots(&lane);
    let before = tree(&roots);
    assert!(!lane.project.join(".pi").exists() && !lane.project.join(".opencode").exists());

    for scope in [false, true] {
        let dry = hooks(&lane, "install", kind, scope, &["--dry-run"]);
        assert!(dry.status.success(), "{dry:?}");
        let text = String::from_utf8(dry.stderr).unwrap();
        assert!(text.contains("Nothing has been written yet."), "{text}");
        assert!(text.contains("Dry run: nothing was written."), "{text}");
        assert_eq!(tree(&roots), before, "a dry run writes nothing");
    }
    let mut undo = Vec::new();
    for (scope, file) in [(false, &user), (true, &workspace)] {
        let install = hooks(&lane, "install", kind, scope, &[]);
        assert!(install.status.success(), "{install:?}");
        let line = undo_line(&install.stderr, kind);
        let text = fs::read_to_string(file).unwrap();
        let mut header = text.lines();
        let first = header.next().unwrap();
        assert!(
            first.starts_with(&format!("// ARC-owned {} ", kind.display())),
            "{first}"
        );
        assert_eq!(header.next().unwrap(), format!("// Undo: {line}"));
        assert!(
            text.contains(env!("CARGO_BIN_EXE_arcctl")),
            "the installed path"
        );
        undo.push(line);
    }
    for project in [None, Some(lane.project.as_path())] {
        let entry = health(&lane, kind, project);
        assert_eq!(entry["health"]["state"], "pass", "{entry}");
        assert!(entry["probe_job_id"].is_string(), "{entry}");
        assert_eq!(entry["override_warnings"], serde_json::json!([]), "{entry}");
    }
    // Both scopes' files loaded in one session manage the command once;
    // another command passes unchanged.
    let both = deliver(&lane, kind, &[&user, &workspace], "cargo build", &[0]);
    managed(&both.commands[0], kind);
    let other = deliver(&lane, kind, &[&user, &workspace], "ls -la", &[0]);
    assert_eq!(other.commands, ["ls -la"]);

    // The printed Undo commands, verbatim, as the user's shell runs them.
    let arcctl_dir = Path::new(env!("CARGO_BIN_EXE_arcctl")).parent().unwrap();
    let mut path = arcctl_dir.as_os_str().to_os_string();
    path.push(":");
    path.push(&lane.daemon.path);
    for line in &undo {
        let mut shell = lane.shell(&lane.project, line);
        shell.env("PATH", &path);
        let output = lane.daemon.output(&mut shell, "undo");
        assert!(output.status.success(), "{line}: {output:?}");
    }
    assert_eq!(tree(&roots), before, "original bytes and directories");
    let again = hooks(&lane, "uninstall", kind, false, &[]);
    assert!(again.status.success(), "uninstall twice: {again:?}");

    // A user's own file at ARC's path is refused and kept.
    fs::create_dir_all(workspace.parent().unwrap()).unwrap();
    fs::write(&workspace, "// the user's file\n").unwrap();
    for action in ["install", "uninstall"] {
        let refused = hooks(&lane, action, kind, true, &[]);
        assert!(!refused.status.success(), "{refused:?}");
        let text = String::from_utf8(refused.stderr).unwrap();
        assert!(text.contains("A file ARC did not write"), "{text}");
        assert_eq!(fs::read(&workspace).unwrap(), b"// the user's file\n");
    }
}

#[test]
fn pi_notice_dry_run_health_and_undo_restore_both_scopes_byte_for_byte() {
    install_round_trip_in_both_scopes(Kind::Pi);
}

#[test]
fn opencode_notice_dry_run_health_and_undo_restore_both_scopes_byte_for_byte() {
    install_round_trip_in_both_scopes(Kind::Opencode);
}

/// (d): with the vendor's switch OFF the command passes unchanged and no
/// job exists; with arcctl unavailable the file passes it unchanged with
/// one stderr line; with the daemon down the managed command still runs
/// once, unchanged, after hook-exec's own TRACKING_UNAVAILABLE notice.
fn switch_off_and_fail_open(kind: Kind) {
    let _serial = coordination::serial();
    let mut lane = Lane::start();
    let install = hooks(&lane, "install", kind, false, &[]);
    assert!(install.status.success(), "{install:?}");
    let file = kind.user_file(&lane);
    let expected = lane.direct("cargo build");
    let jobs = lane.jobs();

    lane.arcctl_ok(&["plugins", "disable", kind.id()]);
    let off = deliver(&lane, kind, &[&file], "cargo build", &[0]);
    assert_eq!(off.commands, ["cargo build"], "passed through");
    assert!(off.stderr.is_empty(), "{off:?}");
    assert_eq!(lane.jobs(), jobs, "no job while OFF");
    lane.arcctl_ok(&["plugins", "enable", kind.id()]);
    let on = deliver(&lane, kind, &[&file], "cargo build", &[0]);
    managed(&on.commands[0], kind);

    // Installed through an arcctl that is then removed.
    let copy = lane.scratch("arcctl-copy");
    fs::create_dir(&copy).unwrap();
    let arcctl = copy.join("arcctl");
    fs::copy(env!("CARGO_BIN_EXE_arcctl"), &arcctl).unwrap();
    let mut command = Command::new(&arcctl);
    command
        .args(["hooks", "install", kind.id(), "--scope", "user"])
        .env_clear()
        .env("HOME", lane.home())
        .env("PATH", &lane.daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &lane.daemon.fixture.socket)
        .env(arc_core::ARC_DB_PATH, &lane.daemon.fixture.database)
        .current_dir(&lane.project);
    instrumentation::forward(&mut command);
    let output = lane.daemon.output(&mut command, "install through the copy");
    assert!(output.status.success(), "{output:?}");
    fs::remove_file(&arcctl).unwrap();
    let missing = deliver(&lane, kind, &[&file], "cargo build", &[0]);
    assert_eq!(missing.commands, ["cargo build"], "failed open");
    let lines: Vec<_> = missing.stderr.lines().collect();
    assert_eq!(lines.len(), 1, "{missing:?}");
    assert!(
        lines[0].starts_with("ARC: arcctl is unavailable at ")
            && lines[0].ends_with("; the command runs unchanged."),
        "{missing:?}"
    );
    assert_eq!(lane.jobs(), jobs);

    // The real arcctl again, and no daemon.
    let install = hooks(&lane, "install", kind, false, &[]);
    assert!(install.status.success(), "{install:?}");
    lane.daemon.stop();
    let down = deliver(&lane, kind, &[&file], "cargo build", &[0]);
    let command = &down.commands[0];
    assert!(command.contains(" hook-exec "), "{down:?}");
    assert!(command.ends_with(" -- cargo build"), "{down:?}");
    let starts = lane.stub.count();
    let mut run = lane.spawn(&lane.project, command, &[]);
    let status = run.wait("managed build without a daemon");
    assert_eq!(lane.stub.count(), starts + 1, "exactly one start");
    // hook-exec's own fail-open notice precedes the child's unchanged stderr.
    let stderr = String::from_utf8(run.stderr()).unwrap();
    let child = stderr
        .strip_prefix("TRACKING_UNAVAILABLE\n")
        .and_then(|rest| rest.split_once("stub-err\n"))
        .unwrap_or_else(|| panic!("{stderr}"));
    assert!(
        child.0.starts_with("Command started. ") && child.1.is_empty(),
        "{stderr}"
    );
    let ran = lane
        .stub
        .last(run.stdout(), b"stub-err\n".to_vec(), status.code());
    assert!(!assert_unchanged(ran, &expected), "nothing waited");
}

#[test]
fn pi_switch_off_passes_through_and_an_unavailable_arcctl_or_daemon_fails_open() {
    switch_off_and_fail_open(Kind::Pi);
}

#[test]
fn opencode_switch_off_passes_through_and_an_unavailable_arcctl_or_daemon_fails_open() {
    switch_off_and_fail_open(Kind::Opencode);
}
