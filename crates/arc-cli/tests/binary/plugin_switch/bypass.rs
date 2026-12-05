//! VND-007 items 1-2 and VND-014 items 1-2, for each vendor ARC installs
//! into: with the three hooks installed by built `arcctl` in one temporary
//! HOME and one vendor switched OFF through built `arcctl plugins disable`,
//! that vendor's installed hook gives its documented pass-through response,
//! the vendor's unchanged original command reaches the offline `cargo` stub
//! exactly once, exactly as it does with ARC absent, and no ARC table that
//! touches jobs or events gains or loses a row. The other two vendors'
//! events are still rewritten, admitted and recorded, and switching the
//! vendor back ON restores its rewrite.
use super::{
    fixture::{audited, count_of, counts, hook_at, project, recent_jobs, run_command, Stub},
    install, installed_command, rewritten, run_hook, VENDORS,
};
use crate::{coordination, plugins_daemon::Daemon};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// The vendor's contract-derived events: `(settings list, event, original
/// command the vendor runs after a no-decision response)`.
fn events(vendor: &str, project: &Path) -> Vec<(&'static str, Value, Option<&'static str>)> {
    let pre_tool_use = |text: &str| {
        let mut event: Value = serde_json::from_str(text).unwrap();
        event["cwd"] = json!(project);
        event["tool_input"]["command"] = json!("cargo build");
        event
    };
    match vendor {
        "claude" => {
            let session = |name: &str| {
                json!({"session_id": "lane-a-claude-session", "transcript_path": project.join("t.jsonl"),
                    "cwd": project, "hook_event_name": name, "source": "startup", "reason": "exit"})
            };
            vec![
                ("SessionStart", session("SessionStart"), None),
                (
                    "PreToolUse",
                    pre_tool_use(include_str!(
                        "../../fixtures/agent_hooks/claude-recorded-2.1.327-cargo-build.json"
                    )),
                    Some("cargo build"),
                ),
                ("SessionEnd", session("SessionEnd"), None),
            ]
        }
        "codex" => {
            let mut event = pre_tool_use(include_str!(
                "../../fixtures/agent_hooks/codex-pre-tool-use.json"
            ));
            event["tool_input"]["workdir"] = json!(project);
            vec![("PreToolUse", event, Some("cargo build"))]
        }
        _ => {
            let mut recorded = pre_tool_use(include_str!(
                "../../fixtures/agent_hooks/cursor/recorded/preToolUse-cargo-build-rewrite.json"
            ));
            recorded["workspace_roots"] = json!([project]);
            let mut contract = pre_tool_use(include_str!(
                "../../fixtures/agent_hooks/cursor-pre-tool-use.json"
            ));
            contract["tool_input"]["working_directory"] = json!(project);
            contract["workspace_roots"] = json!([project]);
            vec![
                ("preToolUse", recorded, Some("cargo build")),
                ("preToolUse", contract, Some("cargo build")),
            ]
        }
    }
}

/// Built `arcctl plugins enable|disable <vendor>`.
fn switch(daemon: &Daemon, action: &str, vendor: &str) -> String {
    let mut command = daemon.arcctl(&daemon.home);
    command.args(["plugins", action, vendor]);
    let output = daemon.output(&mut command, "arcctl plugins switch");
    assert!(output.status.success(), "{action} {vendor}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// `enabled` of each vendor ARC installs into, from built `arcctl plugins
/// list --json`.
fn listed_enabled(daemon: &Daemon, project: &Path) -> BTreeMap<String, Value> {
    let mut command = daemon.arcctl(project);
    command.args(["plugins", "list", "--json"]);
    let output = daemon.output(&mut command, "arcctl plugins list");
    assert!(output.status.success(), "{output:?}");
    let record: Value = serde_json::from_slice(&output.stdout).unwrap();
    record["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|vendor| {
            (
                vendor["descriptor"]["vendor_id"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                vendor["enabled"].clone(),
            )
        })
        .filter(|(id, _)| ["claude-code", "codex", "cursor"].contains(&id.as_str()))
        .collect()
}

fn catalogue_id(vendor: &str) -> &'static str {
    match vendor {
        "claude" => "claude-code",
        "codex" => "codex",
        _ => "cursor",
    }
}

fn display(vendor: &str) -> &'static str {
    match vendor {
        "claude" => "Claude Code",
        "codex" => "Codex",
        _ => "Cursor",
    }
}

/// The vendor's documented no-decision exit status.
fn pass_through_status(vendor: &str) -> i32 {
    if vendor == "cursor" {
        1
    } else {
        0
    }
}

/// Run one installed hook and return its managed rewrite of `cargo build`.
fn managed(daemon: &Daemon, vendor: &str, event: &Value, input: PathBuf) -> String {
    let (_, settings, key, marker, _) = *VENDORS.iter().find(|v| v.0 == vendor).unwrap();
    let command = installed_command(&daemon.home, settings, key, marker);
    let output = run_hook(daemon, &command, event, input);
    assert_eq!(output.status.code(), Some(0), "{vendor}: {output:?}");
    let response: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{vendor}: {error}: {output:?}"));
    let managed = rewritten(vendor, &response).expect("rewritten command");
    assert!(
        managed.contains(" hook-exec ") && managed.ends_with(" -- cargo build"),
        "{vendor}: {managed}"
    );
    managed
}

/// One full case with `off` switched OFF. Returns the median added
/// PreToolUse latency of the gate for `off` once it is back ON.
pub fn vendor_switched_off_bypasses_arc_and_the_others_are_managed(off: &str) -> Duration {
    let _serial = coordination::serial();
    let mut daemon = Daemon::start();
    let project = project(&daemon.fixture.root);
    let stub = Stub::install(&daemon);
    for (vendor, ..) in VENDORS {
        install(&daemon, vendor);
    }
    let scratch = |name: &str| daemon.fixture.root.join(name);

    // ON by default, then OFF through built arcctl; the catalogue observes it.
    let enabled = listed_enabled(&daemon, &project);
    assert!(
        enabled
            .values()
            .all(|e| *e == json!({"availability": "observed", "value": true})),
        "{enabled:?}"
    );
    let printed = switch(&daemon, "disable", off);
    assert!(
        printed.starts_with(&format!(
            "{}: ARC handling is now OFF (was ON).",
            display(off)
        )),
        "{printed}"
    );
    for (id, value) in listed_enabled(&daemon, &project) {
        let expected = id != catalogue_id(off);
        assert_eq!(
            value,
            json!({"availability": "observed", "value": expected}),
            "{id}"
        );
    }
    let switch_audit_count = |daemon: &Daemon| {
        let query = format!(
            "SELECT count(*) FROM audit_events WHERE event_type='policy.changed' AND entity_id='plugins.{}.enabled'",
            catalogue_id(off)
        );
        let mut command = Command::new("/usr/bin/sqlite3");
        command
            .env_clear()
            .env("HOME", &daemon.home)
            .args([
                "-readonly",
                daemon.fixture.database.to_str().unwrap(),
                &query,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let output = daemon.output(&mut command, "sqlite3 vendor switch audit count");
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout)
            .unwrap()
            .trim()
            .parse::<usize>()
            .unwrap()
    };
    assert_eq!(switch_audit_count(&daemon), 1);

    // The original command with ARC not involved: the comparison baseline.
    let baseline = run_command(&daemon, &stub, &project, "cargo build");
    assert_eq!(baseline.argv, "build");
    assert_eq!(baseline.status, Some(7));
    assert_eq!(baseline.stdout, b"stub-out\n");

    // VND-007: each of the OFF vendor's events passes through unchanged.
    let before = counts(&daemon);
    for (index, (key, event, original)) in events(off, &project).into_iter().enumerate() {
        let (_, settings, _, marker, _) = *VENDORS.iter().find(|v| v.0 == off).unwrap();
        let command = installed_command(&daemon.home, settings, key, marker);
        let starts = stub.count();
        let output = run_hook(
            &daemon,
            &command,
            &event,
            scratch(&format!("off-{index}.json")),
        );
        assert_eq!(
            output.status.code(),
            Some(pass_through_status(off)),
            "{key}: {output:?}"
        );
        assert!(output.stdout.is_empty(), "{key}: {output:?}");
        assert_eq!(
            stub.count(),
            starts,
            "the hook itself never starts the tool"
        );
        if let Some(original) = original {
            // No updated input: the vendor runs its original command.
            assert_eq!(event["tool_input"]["command"], json!(original));
            assert_eq!(run_command(&daemon, &stub, &project, original), baseline);
        }
    }
    // VND-007 item 2 / VND-014 item 1: nothing reached ARC.
    assert_eq!(counts(&daemon), before);
    assert!(recent_jobs(&daemon.fixture.socket).is_empty());

    // VND-014 item 2: the other vendors are still rewritten, admitted and
    // recorded, in the same run.
    let mut jobs = 0;
    for (other, ..) in VENDORS.iter().filter(|v| v.0 != off) {
        let (_, event, _) = events(other, &project)
            .into_iter()
            .find(|(key, ..)| key.eq_ignore_ascii_case("PreToolUse"))
            .unwrap();
        let command = managed(&daemon, other, &event, scratch(&format!("{other}-on.json")));
        let ran = run_command(&daemon, &stub, &project, &command);
        assert_eq!(ran.argv, "build", "{other}");
        assert_eq!(ran.status, Some(7), "{other}: {ran:?}");
        jobs += 1;
        assert_eq!(recent_jobs(&daemon.fixture.socket).len(), jobs, "{other}");
        let now = counts(&daemon);
        assert_eq!(count_of(&now, "jobs"), jobs, "{other}");
        assert_eq!(count_of(&now, "job_lifecycle"), jobs, "{other}");
    }

    // Switching back ON restores the vendor's rewrite.
    let printed = switch(&daemon, "enable", off);
    assert!(
        printed.starts_with(&format!(
            "{}: ARC handling is now ON (was OFF).",
            display(off)
        )),
        "{printed}"
    );
    assert_eq!(switch_audit_count(&daemon), 2);
    let (_, event, _) = events(off, &project)
        .into_iter()
        .find(|(key, ..)| key.eq_ignore_ascii_case("PreToolUse"))
        .unwrap();
    managed(&daemon, off, &event, scratch("restored.json"));
    if off == "claude" {
        // Session events reach ARC again once Claude Code is back ON.
        let (_, settings, _, marker, _) = VENDORS[0];
        let command = installed_command(&daemon.home, settings, "SessionStart", marker);
        let (_, start, _) = events(off, &project).remove(0);
        let opened = (0..5).any(|attempt| {
            run_hook(
                &daemon,
                &command,
                &start,
                scratch(&format!("session-{attempt}.json")),
            );
            audited(&daemon, "session.opened") > 0
        });
        assert!(
            opened,
            "SessionStart was never recorded with Claude Code ON"
        );
    }

    // The gate's added PreToolUse latency: the same hook with the
    // advertising daemon, and with no daemon to ask.
    let latency = gate_latency(&daemon, off, &event);
    daemon.stop();
    latency
}

/// Median wall time of the vendor's installed PreToolUse hook with the
/// advertising daemon, minus the same hook with no daemon to ask.
fn gate_latency(daemon: &Daemon, vendor: &str, event: &Value) -> Duration {
    let (_, settings, key, marker, _) = *VENDORS.iter().find(|v| v.0 == vendor).unwrap();
    let command = installed_command(&daemon.home, settings, key, marker);
    let input = daemon.fixture.root.join("latency.json");
    let median = |socket: &Path| {
        let mut samples: Vec<Duration> = (0..5)
            .map(|_| {
                let started = Instant::now();
                let output = hook_at(daemon, &command, event, &input, socket);
                let elapsed = started.elapsed();
                assert!(output.status.success(), "{vendor}: {output:?}");
                assert!(
                    rewritten(vendor, &serde_json::from_slice(&output.stdout).unwrap()).is_some()
                );
                elapsed
            })
            .collect();
        samples.sort();
        samples[samples.len() / 2]
    };
    let with_daemon = median(&daemon.fixture.socket);
    let without = median(&daemon.fixture.root.join("absent/arc.sock"));
    let added = with_daemon.saturating_sub(without);
    eprintln!(
        "{vendor}: PreToolUse hook median {with_daemon:?} with the switch read, {without:?} with no daemon; the gate adds about {added:?}"
    );
    added
}
