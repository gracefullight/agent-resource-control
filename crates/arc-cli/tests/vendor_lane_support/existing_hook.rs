//! The seam each lane binary runs once: today's installed Claude Code hook
//! driven through the harness, so a lane starts from a passing production
//! path. Exercises existing behaviour only.
use super::{assert_unchanged, eventually, json, snapshot, Lane};
use serde_json::{json, Value};
use std::fs;

const RECORDED: &str =
    include_str!("../fixtures/agent_hooks/claude-recorded-2.1.327-cargo-build.json");
const SETTINGS: &str = include_str!("../fixtures/agent_hooks/claude/settings.json");

/// Install Claude Code in both scopes over existing settings; the installed
/// user hook's rewritten `cargo build` waits on a held Build permit, then
/// runs exactly once with the direct run's argv, cwd, environment, streams
/// and exit status; a duplicated delivery names the same event; uninstall
/// restores both settings files byte for byte.
pub fn drive_installed_claude_code_hook(lane: &Lane) {
    let user = lane.home().join(".claude/settings.json");
    let workspace = lane.project.join(".claude/settings.json");
    // The installers re-encode settings canonically (sorted keys, two-space
    // indent, trailing newline; contract.md "Byte identity"), so the user's
    // file starts in that form and must come back byte for byte.
    let value: Value = serde_json::from_str(SETTINGS).unwrap();
    let mut canonical = serde_json::to_vec_pretty(&value).unwrap();
    canonical.push(b'\n');
    for path in [&user, &workspace] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, &canonical).unwrap();
    }
    let before = snapshot(&[user.clone(), workspace.clone()]);
    let project = lane.project.to_str().unwrap();
    lane.arcctl_ok(&["hooks", "install", "claude-code", "--scope", "user"]);
    lane.arcctl_ok(&[
        "hooks",
        "install",
        "claude",
        "--scope",
        "workspace",
        "--workspace",
        project,
    ]);
    let settings: Value = serde_json::from_slice(&fs::read(&user).unwrap()).unwrap();
    let hook = settings["hooks"]["PreToolUse"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|group| group["hooks"][0]["command"].as_str())
        .find(|command| command.contains("# ARC Claude Code hook id="))
        .expect("the installed ARC entry")
        .to_owned();

    let expected = lane.direct("cargo build");
    assert_eq!(lane.stub.count(), 1);
    let mut event: Value = serde_json::from_str(RECORDED).unwrap();
    event["cwd"] = json!(lane.project);
    let reply = lane.run_hook(&hook, &json(&event), &lane.project);
    assert!(reply.status.success(), "{reply:?}");
    let reply: Value = serde_json::from_slice(&reply.stdout).unwrap();
    let mut updated = reply["hookSpecificOutput"]["updatedInput"].clone();
    let managed = updated["command"].as_str().unwrap().to_owned();
    assert!(managed.contains(" hook-exec --arc-event "), "{managed}");
    assert!(managed.ends_with(" -- cargo build"), "{managed}");
    updated["command"] = json!("cargo build");
    assert_eq!(updated, event["tool_input"], "only the command changes");
    // A duplicated delivery of the same event names the same event key
    // (the measured hook overhead may differ).
    let again = lane.run_hook(&hook, &json(&event), &lane.project);
    let again: Value = serde_json::from_slice(&again.stdout).unwrap();
    let again = again["hookSpecificOutput"]["updatedInput"]["command"]
        .as_str()
        .unwrap();
    assert_eq!(event_key(again), event_key(&managed));

    let holder = lane.hold_build_permit();
    let mut run = lane.spawn(&lane.project, &managed, &[]);
    eventually("the managed build is queued behind the holder", || {
        lane.queued() == 1
    });
    assert_eq!(lane.stub.count(), 1, "the managed build waits");
    holder.release();
    let status = run.wait("managed build");
    assert_eq!(lane.stub.count(), 2, "exactly one start");
    let ran = lane.stub.last(run.stdout(), run.stderr(), status.code());
    assert!(assert_unchanged(ran, &expected), "it waited in the queue");

    lane.arcctl_ok(&["hooks", "uninstall", "claude", "--scope", "user"]);
    lane.arcctl_ok(&[
        "hooks",
        "uninstall",
        "claude-code",
        "--scope",
        "workspace",
        "--workspace",
        project,
    ]);
    assert_eq!(snapshot(&[user, workspace]), before, "original bytes");
}

/// The `--arc-event` key of a managed command.
pub fn event_key(command: &str) -> &str {
    let (_, rest) = command
        .split_once(" --arc-event ")
        .unwrap_or_else(|| panic!("no event key: {command}"));
    let key = &rest[..64];
    assert!(key.bytes().all(|b| b.is_ascii_hexdigit()), "{command}");
    key
}
