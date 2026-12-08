//! The global Governor switch OFF on the job path (SRS 7.3 L622, L623,
//! L625; 15.4 L2116): closing items of "§7.3 L622" and "§7.3 L625".
use super::{
    fixture::{count_of, counts},
    rig::{Rig, CLASSES},
};
use serde_json::{json, Value};

/// `arcctl daemon pause|resume --json`: the committed Governor switch.
fn governor(rig: &Rig, action: &str) -> Value {
    let reply = rig.json(&["daemon", action, "--json"]);
    let switch = reply["switch"].clone();
    assert_eq!(switch["enabled"], json!(action == "resume"), "{reply}");
    switch
}

/// The rows a forwarded hook event or admission request would add. The
/// running holder's own Meter samples are left out.
fn forwarded(rig: &Rig) -> Vec<usize> {
    let now = counts(&rig.daemon);
    [
        "jobs",
        "job_lifecycle",
        "traffic_entries",
        "permits",
        "governor_jobs",
        "agent_sessions",
    ]
    .map(|table| count_of(&now, table))
    .to_vec()
}

/// The installed Claude Code and Codex hooks, each vendor's plugin switch
/// ON, with the global Governor switch committed OFF: both give their
/// documented pass-through response (exit 0, no output) to every event,
/// including Claude Code's SessionStart, so they forward no admission request
/// and nothing else. Over each vendor's whole tool call ([`Rig::tool_call`]:
/// the hook, then the command its response leaves the vendor) the stub
/// starts exactly once, with argv, cwd, environment, both streams and exit
/// status equal to `command` run with ARC absent.
fn hooks_forward_nothing(rig: &Rig, command: &str, tag: &str) {
    let baseline = rig.run(command);
    let enabled = rig.json(&["plugins", "list", "--json"]);
    assert!(enabled.to_string().contains("\"value\":true"), "{enabled}");
    let before = counts(&rig.daemon);
    for vendor in ["claude", "codex"] {
        let (output, ran) = rig.tool_call(vendor, command, tag);
        assert_eq!(output.status.code(), Some(0), "{vendor}: {output:?}");
        assert!(output.stdout.is_empty(), "{vendor}: {output:?}");
        assert_eq!(ran, baseline, "{vendor}");
    }
    // Claude Code's session event is not forwarded either.
    let (_, settings, _, marker, _) = crate::plugin_switch::VENDORS[0];
    let session =
        crate::plugin_switch::installed_command(&rig.daemon.home, settings, "SessionStart", marker);
    let start = json!({"session_id": "lane-a-l625", "transcript_path": rig.project.join("t.jsonl"),
        "cwd": rig.project, "hook_event_name": "SessionStart", "source": "startup"});
    let output = crate::plugin_switch::run_hook(
        &rig.daemon,
        &session,
        &start,
        rig.root().join("session.json"),
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(counts(&rig.daemon), before);
}

/// L625 items 1-2, before any job exists: with each vendor's plugin switch
/// ON (both hooks rewrite `cargo build` to `hook-exec` while the Governor is
/// ON) and `governor.enabled` committed OFF, [`hooks_forward_nothing`]: no
/// ARC table gains or loses a row and no job exists; the vendor's original
/// `cargo build` runs once with argv, cwd, environment, both streams and
/// exit status equal to ARC absent. Resumed, both hooks rewrite again.
pub fn l625_governor_off_installed_claude_code_and_codex_hooks_forward_nothing(rig: &Rig) {
    assert!(rig.job_ids().is_empty());
    for vendor in ["claude", "codex"] {
        rig.rewrite(vendor, "cargo build", "on");
    }
    assert_eq!(governor(rig, "pause")["revision"], json!(1));
    hooks_forward_nothing(rig, "cargo build", "l625");
    assert!(rig.job_ids().is_empty());
    assert_eq!(governor(rig, "resume")["revision"], json!(2));
    for vendor in ["claude", "codex"] {
        rig.rewrite(vendor, "cargo build", "resumed");
    }
}

/// L622 items 1-2: with `governor.enabled` committed OFF over the RUNNING
/// holder (L623: it keeps running on its ACTIVE permit), Build, Test and
/// Lint each complete on `arcctl exec` and `arcctl hook-exec` although the
/// holder holds the whole budget: none queued or holds a permit
/// (UNRESERVED), and each stub start equals running the command with ARC
/// absent. On the installed hook route (Claude Code for Build and Lint,
/// Codex for Test) none reaches ARC at all (no job, no queue entry, permit
/// or session row) and, over the vendor's whole tool call
/// ([`Rig::tool_call`]), its original command starts once, unchanged. The
/// holder is never signalled and exits with its own status; resumed (the
/// Governor's fourth revision, after L625's pause and resume), the next job
/// is admitted on a permit.
pub fn l622_governor_off_admits_and_queues_no_build_test_or_lint_job_on_any_route(rig: &Rig) {
    let (holder, holder_id) = rig.hold();
    assert_eq!(governor(rig, "pause")["revision"], json!(3));
    assert_eq!(rig.permit(&holder_id), "ACTIVE");
    assert_eq!(rig.job(&holder_id).outcome, "-");
    for (index, (class, command)) in CLASSES.into_iter().enumerate() {
        let baseline = rig.run(command);
        for source in [rig.exec_source(command), rig.hook_exec_source(command)] {
            let (ran, job) = rig.run_recorded(&source);
            assert_eq!(ran, baseline, "{source}");
            assert_eq!(
                (job.class.as_str(), job.outcome.as_str(), job.permits),
                (class, "EXITED", 0),
                "{source}: {job:?}"
            );
            assert_eq!(job.governor_mode, "UNRESERVED", "{source}: {job:?}");
        }
        let vendor = if index == 1 { "codex" } else { "claude" };
        let before = forwarded(rig);
        let (output, ran) = rig.tool_call(vendor, command, &format!("off-{class}"));
        assert_eq!(output.status.code(), Some(0), "{vendor}: {output:?}");
        assert!(output.stdout.is_empty(), "{vendor} {command}: {output:?}");
        assert_eq!(ran, baseline, "{vendor} {command}");
        assert_eq!(forwarded(rig), before, "{vendor} {command}");
    }
    assert_eq!(rig.permit(&holder_id), "ACTIVE");
    assert_eq!(governor(rig, "resume")["revision"], json!(4));
    rig.release(holder, &holder_id);
    let (_, job) = rig.run_recorded(&rig.exec_source("cargo build"));
    assert_eq!(
        (job.permits, job.governor_mode.as_str()),
        (1, "SCHEDULED"),
        "{job:?}"
    );
}
