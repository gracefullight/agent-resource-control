//! Kiro through its installed ARC hook file (kiro.dev/docs/hooks): Guard on
//! the Pre Tool Use block (nonzero exit, reason on stderr) and the Managed
//! Launcher.
use super::common::{self, REDIRECT};
use crate::{
    coordination,
    vendor_lane_support::{snapshot, Lane},
};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, process::Output};

/// The documented Pre Tool Use payload (`hook_event_name`, `cwd`,
/// `session_id`, `tool_name`, `tool_input`) for `cargo build`.
fn event(lane: &Lane) -> Value {
    json!({
        "hook_event_name": "PreToolUse",
        "cwd": lane.project,
        "session_id": "kiro-session-7f3a",
        "tool_name": "shell",
        "tool_input": {"command": "cargo build"},
    })
}

fn hook(path: &PathBuf) -> String {
    let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(file["version"], "v1");
    let hook = &file["hooks"][0];
    assert_eq!(
        (hook["trigger"].as_str(), hook["matcher"].as_str()),
        (Some("PreToolUse"), Some("shell"))
    );
    hook["action"]["command"].as_str().unwrap().to_owned()
}

/// Kiro's documented Pre Tool Use outcome: any nonzero exit blocks the call.
fn blocks(reply: &Output) -> bool {
    reply.status.code() != Some(0)
}

/// The denial through Kiro's host step: exit 2 with the reason on stderr,
/// the tool never runs and nothing starts; returns the managed command.
fn denied(lane: &Lane, command: &str, event: &Value) -> String {
    let (starts, jobs) = (lane.stub.count(), lane.jobs());
    let (reply, ran) = common::vendor_host(lane, command, event, &[], blocks);
    assert!(ran.is_none(), "a denied call runs nothing: {reply:?}");
    assert_eq!(reply.status.code(), Some(2), "{reply:?}");
    assert!(reply.stdout.is_empty(), "{reply:?}");
    assert_eq!(
        (lane.stub.count(), lane.jobs()),
        (starts, jobs),
        "a denied command has zero starts"
    );
    let reason = String::from_utf8(reply.stderr).unwrap();
    assert!(
        reason.contains("ARC Guard denied `cargo build`") && reason.contains(REDIRECT),
        "{reason}"
    );
    common::managed_from(&reason)
}

/// (a) zero starts on deny, and the verbatim managed command waits on the
/// held Build permit, then runs once unchanged; (b) duplicate deliveries;
/// (d) switch-OFF pass-through and fail-open; (f) health.
#[test]
fn kiro_guard_denies_and_the_named_managed_command_runs_once_under_the_held_permit() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    lane.arcctl_ok(&["hooks", "install", "kiro", "--scope", "user"]);
    let command = hook(&lane.home().join(".kiro/hooks/arc-guard.json"));
    assert!(
        command.ends_with(" hooks run kiro # ARC Kiro hook"),
        "{command}"
    );

    let expected = lane.direct("cargo build");
    let managed = denied(&lane, &command, &event(&lane));
    // Kiro documents no tool-call id (kiro.dev/docs/hooks/types): the
    // documented payload names no event, so a repeated delivery gives the
    // same unkeyed command and the job is not attributed to Kiro. VND-009
    // items 1-2 have no documented-path proof for Kiro.
    assert!(managed.contains(" hook-exec -- cargo build"), "{managed}");
    assert!(
        !managed.contains(" --arc-event ") && !managed.contains(" --arc-vendor "),
        "{managed}"
    );
    assert_eq!(denied(&lane, &command, &event(&lane)), managed);
    common::runs_once_under_the_held_permit(&lane, &managed, &expected);
    common::attributed_without_raw_ids(&lane, "kiro", 0, &["kiro-session-7f3a"]);

    // Beyond the documented payload: one that carries `tool_use_id` is
    // keyed, and its repeated delivery joins the job of the first.
    let mut keyed = event(&lane);
    keyed["tool_use_id"] = json!("tooluse_kiro_1");
    let first = denied(&lane, &command, &keyed);
    assert!(
        first.contains(" hook-exec --arc-event ") && first.contains(" --arc-vendor kiro "),
        "{first}"
    );
    let again = denied(&lane, &command, &keyed);
    let key = |text: &str| text.split_once(" --arc-event ").unwrap().1[..64].to_owned();
    assert_eq!(key(&again), key(&first));
    let mut run = lane.spawn(&lane.project, &first, &[]);
    assert_eq!(run.wait("keyed managed build").code(), Some(7));
    common::duplicate_joins_the_same_job(&lane, &again);
    common::attributed_without_raw_ids(&lane, "kiro", 1, &["kiro-session-7f3a", "tooluse_kiro_1"]);

    // A command Kiro should simply run passes with exit 0 and no output,
    // and Kiro runs it.
    let mut other = event(&lane);
    other["tool_input"]["command"] = json!("ls -la");
    let (reply, ran) = common::vendor_host(&lane, &command, &other, &[], blocks);
    assert!(
        reply.status.success() && reply.stdout.is_empty() && reply.stderr.is_empty(),
        "{reply:?}"
    );
    assert!(ran.is_some_and(|ran| ran.status.success()));

    common::switch_off_passes_through(&lane, "kiro", &expected, || {
        common::vendor_host(&lane, &command, &event(&lane), &[], blocks)
    });
    common::fails_open(&lane, &expected, |socket| {
        common::vendor_host(
            &lane,
            &command,
            &event(&lane),
            &[(arc_core::ARC_SOCKET_PATH, socket)],
            blocks,
        )
    });
    common::health_passes(&lane, "kiro");
}

/// (c) install then uninstall restores the original bytes in both scopes,
/// with another hook file beside ARC's untouched; (e) the notice before
/// the first write, a dry run that writes nothing and the verbatim Undo.
#[test]
fn kiro_install_and_uninstall_restore_both_scopes_with_consent_and_verbatim_undo() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    let user_dir = lane.home().join(".kiro/hooks");
    let project_dir = lane.project.join(".kiro/hooks");
    let lint = br#"{"version":"v1","hooks":[{"name":"lint","trigger":"PostFileSave","action":{"type":"command","command":"npm run lint"}}]}"#;
    for dir in [&user_dir, &project_dir] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("lint.json"), lint).unwrap();
    }
    let files = [
        user_dir.join("lint.json"),
        user_dir.join("arc-guard.json"),
        project_dir.join("lint.json"),
        project_dir.join("arc-guard.json"),
    ];
    let before = snapshot(&files);
    let project = lane.project.to_str().unwrap();
    let user_undo = common::install_with_consent(
        &lane,
        &["hooks", "install", "kiro", "--scope", "user"],
        &files[..2],
    );
    assert_eq!(user_undo, "arcctl hooks uninstall kiro --scope user");
    let workspace_undo = common::install_with_consent(
        &lane,
        &[
            "hooks",
            "install",
            "kiro",
            "--scope",
            "workspace",
            "--workspace",
            project,
        ],
        &files[2..],
    );
    assert_eq!(
        fs::read(&files[0]).unwrap(),
        lint,
        "another hook file is never edited"
    );
    // Reinstalling is idempotent; a foreign arc-guard.json is refused.
    let installed = snapshot(&files);
    lane.arcctl_ok(&["hooks", "install", "kiro", "--scope", "user"]);
    assert_eq!(snapshot(&files), installed);
    common::run_verbatim(&lane, &user_undo);
    common::run_verbatim(&lane, &workspace_undo);
    assert_eq!(snapshot(&files), before, "original bytes in both scopes");
    fs::write(&files[1], lint).unwrap();
    let refused = lane.arcctl(&["hooks", "install", "kiro", "--scope", "user"]);
    assert!(!refused.status.success(), "{refused:?}");
    assert_eq!(fs::read(&files[1]).unwrap(), lint, "nothing was written");
    fs::remove_file(&files[1]).unwrap();
}

/// (g) `arcctl launch kiro -- kiro-cli ...`: the Managed Launcher fallback.
#[test]
fn kiro_launch_runs_the_fixture_agent_under_arc_management() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    common::launch_runs_the_agent_under_arc(&lane, "kiro", "kiro-cli");
}
