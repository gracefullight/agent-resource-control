//! The Guard grade's install path (contract D1) through built `arcctl`:
//! the default Cursor install stays byte-identical to the pre-Guard
//! installer's, the Guard install's notice describes the Guard entry
//! before any write, it replaces the ARC rewrite entry and keeps the
//! user's hooks, the default install switches back, and uninstall and
//! `plugins health` recognise the Guard entry.
use crate::{
    coordination,
    plugins_daemon::Daemon,
    support::{arcctl, cursor_agent, install_guard, quoted_arcctl, settings, Stub},
};
use serde_json::json;
use std::fs;

/// The bytes the pre-Guard installer (tree a24aa7ff, built from
/// `git archive c5522518`) writes into a fresh HOME, with the built
/// arcctl's absolute path at `ARCCTL`.
const FRESH: &str = "{\n  \"hooks\": {\n    \"preToolUse\": [\n      {\n        \"command\": \"'ARCCTL' hooks run cursor # ARC_CURSOR_HOOK_V1\",\n        \"matcher\": \"^Shell$\"\n      }\n    ]\n  },\n  \"version\": 1\n}\n";

/// A user's own hooks, including a beforeShellExecution entry of theirs.
const USER: &str = "{\n  \"version\": 1,\n  \"hooks\": {\n    \"beforeShellExecution\": [{\"command\": \"./audit.sh\"}],\n    \"preToolUse\": [{\"command\": \"./mine.sh\", \"matcher\": \"^Read$\"}],\n    \"stop\": [{\"command\": \"x\"}]\n  }\n}\n";

/// The same pre-Guard installer's bytes for [`USER`].
const USER_INSTALLED: &str = "{\n  \"hooks\": {\n    \"beforeShellExecution\": [\n      {\n        \"command\": \"./audit.sh\"\n      }\n    ],\n    \"preToolUse\": [\n      {\n        \"command\": \"./mine.sh\",\n        \"matcher\": \"^Read$\"\n      },\n      {\n        \"command\": \"'ARCCTL' hooks run cursor # ARC_CURSOR_HOOK_V1\",\n        \"matcher\": \"^Shell$\"\n      }\n    ],\n    \"stop\": [\n      {\n        \"command\": \"x\"\n      }\n    ]\n  },\n  \"version\": 1\n}\n";

fn hooks_file(daemon: &Daemon) -> String {
    fs::read_to_string(daemon.home.join(".cursor/hooks.json")).unwrap()
}

fn golden(text: &str) -> String {
    text.replace("ARCCTL", env!("CARGO_BIN_EXE_arcctl"))
}

/// ADR-006 item 2, D1: the default `hooks install cursor` (no `--grade`)
/// writes exactly the pre-Guard installer's bytes, into a fresh HOME and
/// over a user's own hooks, and no ARC beforeShellExecution entry.
#[test]
fn adr_006_guard_default_cursor_install_is_byte_identical_to_the_pre_guard_installer() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    arcctl(&daemon, &["hooks", "install", "cursor", "--scope", "user"]);
    assert_eq!(hooks_file(&daemon), golden(FRESH));
    fs::write(daemon.home.join(".cursor/hooks.json"), USER).unwrap();
    // A fresh owner record: the earlier ARC entry is no longer in the file.
    fs::remove_file(daemon.home.join(".cursor/.hooks.json.arc.lock")).unwrap();
    arcctl(&daemon, &["hooks", "install", "cursor", "--scope", "user"]);
    assert_eq!(hooks_file(&daemon), golden(USER_INSTALLED));
}

/// ADR-006 item 2, D1, VND-008: the Guard install prints its command, the
/// Can block line and the fail-open cases before writing, replaces the ARC
/// preToolUse entry with one ARC beforeShellExecution entry and keeps the
/// user's hooks; the default install moves ARC back; uninstall removes the
/// Guard entry and keeps the user's hooks.
#[test]
fn adr_006_guard_install_replaces_the_rewrite_entry_keeps_user_hooks_and_uninstalls() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    fs::create_dir_all(daemon.home.join(".cursor")).unwrap();
    fs::write(daemon.home.join(".cursor/hooks.json"), USER).unwrap();
    arcctl(&daemon, &["hooks", "install", "cursor", "--scope", "user"]);
    let (notice, command) = install_guard(&daemon);
    let guard = format!(
        "{} hooks run cursor --grade guard # ARC_CURSOR_HOOK_V1",
        quoted_arcctl()
    );
    assert_eq!(command, guard);
    for line in [
        format!("Runs on each tool call: {guard} (beforeShellExecution"),
        "Can block: a local build, test, lint, typecheck, dev-server or watch Shell command".into(),
        "exec -- <the same command>".into(),
        "every case where the daemon cannot be asked are allowed unchanged".into(),
        "Undo: arcctl hooks uninstall cursor --scope user".into(),
    ] {
        assert!(notice.contains(&line), "{line}\n{notice}");
    }
    assert!(
        notice.find("Can block:") < notice.find("Installed the ARC hook"),
        "{notice}"
    );
    let value = settings(&daemon);
    assert_eq!(
        value["hooks"]["beforeShellExecution"],
        json!([{"command": "./audit.sh"}, {"command": guard}])
    );
    assert_eq!(
        value["hooks"]["preToolUse"],
        json!([{"command": "./mine.sh", "matcher": "^Read$"}])
    );
    assert_eq!(value["hooks"]["stop"], json!([{"command": "x"}]));

    arcctl(&daemon, &["hooks", "install", "cursor", "--scope", "user"]);
    assert_eq!(hooks_file(&daemon), golden(USER_INSTALLED));
    install_guard(&daemon);
    arcctl(
        &daemon,
        &["hooks", "uninstall", "cursor", "--scope", "user"],
    );
    let value = settings(&daemon);
    assert_eq!(
        value["hooks"]["beforeShellExecution"],
        json!([{"command": "./audit.sh"}])
    );
    assert_eq!(
        value["hooks"]["preToolUse"],
        json!([{"command": "./mine.sh", "matcher": "^Read$"}])
    );
    // `--grade` belongs to Cursor only; nothing is written for another vendor.
    let mut refused = daemon.arcctl(&daemon.home);
    refused.args([
        "hooks", "install", "claude", "--grade", "guard", "--scope", "user",
    ]);
    let output = daemon.output(&mut refused, "claude --grade guard");
    assert!(!output.status.success(), "{output:?}");
    assert!(!daemon.home.join(".claude").exists());
}

/// VND-012 for the Guard grade: `plugins health --json` finds the Guard
/// entry, probes it with a beforeShellExecution event, runs the denial's
/// `arcctl exec` command and records exactly one probe job.
#[test]
fn adr_006_guard_health_probes_the_guard_entry_through_its_denial() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    let _stub = Stub::install(&daemon);
    cursor_agent(&daemon, true);
    install_guard(&daemon);
    // A fixture TMPDIR, so the probe directory is observable and removed.
    let tmp = daemon.fixture.root.join("tmp");
    fs::create_dir_all(&tmp).unwrap();
    let mut command = daemon.arcctl(&daemon.home);
    command
        .args(["plugins", "health", "--json"])
        .env("TMPDIR", &tmp);
    let output = daemon.output(&mut command, "arcctl plugins health");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        fs::read_dir(&tmp).unwrap().count(),
        0,
        "probe directory removed"
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let cursor = report["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["vendor"] == "cursor")
        .unwrap()
        .clone();
    assert_eq!(cursor["health"]["state"], "pass", "{report}");
    assert!(cursor["probe_job_id"].is_string(), "{report}");
}
