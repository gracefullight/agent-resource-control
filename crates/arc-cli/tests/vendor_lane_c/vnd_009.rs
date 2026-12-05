//! VND-009 items 1-2 for the three adapters ARC shipped first: through the
//! installed hook in a temporary HOME, the events of one session and tool
//! call attach to one job, and a duplicated delivery of that event is
//! attributed to the same job. Each event is the vendor's recorded or
//! contract-derived `cargo build` PreToolUse payload.
use super::extension::{assert_no_raw_ids, keyed};
use crate::{
    coordination,
    vendor_lane_support::{existing_hook::event_key, json, Lane},
};
use serde_json::{json, Value};
use std::fs;

const CLAUDE: &str =
    include_str!("../fixtures/agent_hooks/claude-recorded-2.1.327-cargo-build.json");
const CODEX: &str = include_str!("../fixtures/agent_hooks/codex-pre-tool-use.json");
const CURSOR: &str =
    include_str!("../fixtures/agent_hooks/cursor/recorded/preToolUse-cargo-build-rewrite.json");

/// The installed PreToolUse hook command in `settings` (not the Claude Code
/// session start and end entries).
fn installed(settings: &Value) -> Option<String> {
    match settings {
        Value::String(command)
            if command.contains(" hooks run ") && !command.contains("event=") =>
        {
            Some(command.clone())
        }
        Value::Array(values) => values.iter().find_map(installed),
        Value::Object(map) => map.values().find_map(installed),
        _ => None,
    }
}

fn duplicate_event_joins_the_same_job(
    vendor: &str,
    settings: &str,
    mut event: Value,
    pointer: &str,
    ids: &[&str],
) {
    let _serial = coordination::serial();
    let lane = Lane::start();
    lane.arcctl_ok(&["hooks", "install", vendor, "--scope", "user"]);
    let settings: Value =
        serde_json::from_slice(&fs::read(lane.home().join(settings)).unwrap()).unwrap();
    let hook = installed(&settings).expect("the installed ARC entry");
    let project = json!(lane.project);
    event["cwd"] = project.clone();
    let input = event["tool_input"].as_object_mut().unwrap();
    input.insert("command".into(), json!("cargo build"));
    for field in ["cwd", "workdir", "working_directory"] {
        if input.contains_key(field) {
            input.insert(field.into(), project.clone());
        }
    }
    let bytes = json(&event);

    let answer = |label: &str| {
        let reply = lane.run_hook(&hook, &bytes, &lane.project);
        assert!(reply.status.success(), "{label}: {reply:?}");
        let reply: Value = serde_json::from_slice(&reply.stdout).unwrap();
        reply
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{label}: {reply}"))
            .to_owned()
    };
    let first = answer("first delivery");
    let again = answer("duplicate delivery");
    assert!(first.ends_with(" -- cargo build"), "{first}");
    assert_eq!(event_key(&again), event_key(&first), "one event, one key");
    for id in ids {
        assert!(!first.contains(id), "{first}");
    }

    let mut run = lane.spawn(&lane.project, &first, &[]);
    assert_eq!(run.wait("first delivery").code(), Some(7));
    assert_eq!(lane.stub.count(), 1);
    let (jobs, duplicates) = keyed(&lane);
    assert_eq!(jobs.len(), 1, "one session/tool call, one job: {jobs:?}");
    assert!(duplicates.is_empty(), "{duplicates:?}");

    let mut run = lane.spawn(&lane.project, &again, &[]);
    assert_eq!(run.wait("duplicate delivery").code(), Some(7));
    assert_eq!(keyed(&lane), (jobs.clone(), jobs), "attributed to that job");
    assert_no_raw_ids(&lane, ids);
}

#[test]
fn vnd_009_claude_code_duplicate_event_joins_the_same_job() {
    duplicate_event_joins_the_same_job(
        "claude-code",
        ".claude/settings.json",
        serde_json::from_str(CLAUDE).unwrap(),
        "/hookSpecificOutput/updatedInput/command",
        &[
            "3acb5359-ba96-4012-935e-ec726553d47c",
            "toolu_013uZbuwaEGmySEFAiGDX8op",
        ],
    );
}

#[test]
fn vnd_009_codex_duplicate_event_joins_the_same_job() {
    duplicate_event_joins_the_same_job(
        "codex",
        ".codex/hooks.json",
        serde_json::from_str(CODEX).unwrap(),
        "/hookSpecificOutput/updatedInput/command",
        &[
            "codex-private-session-fixture",
            "codex-private-tool-fixture",
        ],
    );
}

#[test]
fn vnd_009_cursor_duplicate_event_joins_the_same_job() {
    duplicate_event_joins_the_same_job(
        "cursor",
        ".cursor/hooks.json",
        serde_json::from_str(CURSOR).unwrap(),
        "/updated_input/command",
        &[
            "fe9bd683-50ce-4416-beba-80c68f0fd779",
            "10fc48da-c138-44dd-ab79-532aa2e64d9c",
        ],
    );
}
