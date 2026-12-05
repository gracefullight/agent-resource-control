//! Lane C cases (VND-012 item 1): built `arcctl plugins health --json`
//! against a real resident daemon, with the hooks ARC can install installed by built
//! `arcctl hooks install` in the fixture HOME and the probe's offline
//! `cargo build` stub. `TMPDIR` is a fixture directory, so the probe
//! directory is observable and must be gone afterwards. Uses the fixtures
//! in `plugins_daemon` and `cases`.
use crate::{coordination, native, plugins_daemon::Daemon};
use arc_ipc::{
    jobs::{StatusRequest, StatusResult, OPERATION_JOB_STATUS},
    plugins::{
        health::{HealthReport, HealthScope, HealthState, HealthStep},
        switch::SWITCHABLE,
        VendorId,
    },
};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Output,
};

/// `(hooks spelling, settings file under HOME, PreToolUse key)`.
pub const VENDORS: [(&str, &str, &str); 3] = [
    ("claude", ".claude/settings.json", "PreToolUse"),
    ("codex", ".codex/hooks.json", "PreToolUse"),
    ("cursor", ".cursor/hooks.json", "preToolUse"),
];

/// The vendor a `hooks install` spelling in [`VENDORS`] names.
pub fn hook_vendor(spelling: &str) -> VendorId {
    match spelling {
        "claude" => VendorId::ClaudeCode,
        "codex" => VendorId::Codex,
        "cursor" => VendorId::Cursor,
        other => panic!("{other} is not a hook install spelling"),
    }
}

/// The health `plugins health` reports for every switchable vendor in
/// order: `known` for the vendors a case set up, and `not_installed` for
/// every other (a vendor whose hook ARC cannot install yet has none).
pub fn expected_health(known: &[(VendorId, HealthState)]) -> Vec<(VendorId, HealthState)> {
    SWITCHABLE
        .iter()
        .map(|vendor| {
            let state = known
                .iter()
                .find(|(id, _)| id == vendor)
                .map_or(HealthState::NotInstalled, |(_, state)| state.clone());
            (*vendor, state)
        })
        .collect()
}

pub fn tmpdir(daemon: &Daemon) -> PathBuf {
    let dir = daemon.fixture.root.join("tmp");
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Built `arcctl` with `args`, the fixture environment and fixture TMPDIR.
pub fn arcctl(daemon: &Daemon, args: &[&str]) -> Output {
    let mut command = daemon.arcctl(&daemon.home);
    command.args(args).env("TMPDIR", tmpdir(daemon));
    daemon.output(&mut command, &args.join(" "))
}

pub fn install(daemon: &Daemon, vendor: &str) {
    let output = arcctl(daemon, &["hooks", "install", vendor, "--scope", "user"]);
    assert!(output.status.success(), "{vendor}: {output:?}");
}

pub fn health(daemon: &Daemon) -> (Output, HealthReport) {
    let output = arcctl(daemon, &["plugins", "health", "--json"]);
    let report: HealthReport = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {output:?}"));
    assert!(report.is_valid(), "{report:?}");
    (output, report)
}

/// A user hook script that only records that it ran.
pub fn witness_hook(daemon: &Daemon, name: &str) -> (String, PathBuf) {
    let script = daemon.fixture.root.join(format!("{name}.sh"));
    let ran = daemon.fixture.root.join(format!("{name}.ran"));
    fs::write(
        &script,
        format!("#!/bin/sh\nprintf x >> '{}'\n", ran.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    (script.display().to_string(), ran)
}

/// A user entry for `key` in the vendor's shape, with `matcher` if any.
pub fn user_entry(key: &str, command: &str, matcher: Option<&str>) -> Value {
    let mut entry = if key == "preToolUse" {
        json!({"command": command})
    } else {
        json!({"hooks": [{"type": "command", "command": command}]})
    };
    if let Some(matcher) = matcher {
        entry["matcher"] = json!(matcher);
    }
    entry
}

pub fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn job_found(daemon: &Daemon, id: &str) -> bool {
    let mut stream = native::connect(&daemon.fixture.socket);
    let mut request = arc_ipc::Request::new("health-probe-job", OPERATION_JOB_STATUS);
    request.payload = json!(StatusRequest::ById {
        job_id: id.to_owned().try_into().unwrap()
    });
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    matches!(
        serde_json::from_value(response.result.unwrap()),
        Ok(StatusResult::Found { .. })
    )
}

fn probe_jobs(report: &HealthReport) -> Vec<String> {
    report
        .vendors
        .iter()
        .filter_map(|v| v.probe_job_id.clone())
        .collect()
}

/// VND-012 item 1: with Claude Code and Codex installed (and a user's own
/// Bash hook placed before ARC's), each passes through the execute path and
/// the observe path, the daemon records one distinct probe job each, Cursor
/// is `not_installed`, and the user's hook never runs. Installing Cursor
/// then makes all three pass, each with a new job; the probe directory is
/// removed every time.
#[test]
fn health_passes_each_installed_hook_and_reports_an_absent_one_not_installed() {
    let _serial = coordination::serial();
    let mut daemon = Daemon::start();
    let (script, ran) = witness_hook(&daemon, "user-pre-tool-use");
    let claude = daemon.home.join(".claude/settings.json");
    fs::create_dir_all(claude.parent().unwrap()).unwrap();
    let settings =
        json!({"hooks": {"PreToolUse": [user_entry("PreToolUse", &script, Some("Bash"))]}});
    fs::write(&claude, serde_json::to_vec(&settings).unwrap()).unwrap();
    install(&daemon, "claude");
    install(&daemon, "codex");
    let (output, report) = health(&daemon);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(report.scope, HealthScope::User);
    let states: Vec<_> = report
        .vendors
        .iter()
        .map(|v| (v.vendor, v.health.clone()))
        .collect();
    assert_eq!(
        states,
        expected_health(&[
            (VendorId::ClaudeCode, HealthState::Pass),
            (VendorId::Codex, HealthState::Pass),
        ]),
        "Cursor and every vendor without an installed hook are not_installed"
    );
    let first = probe_jobs(&report);
    assert_eq!(first.len(), 2, "{report:?}");
    assert_ne!(first[0], first[1]);
    assert!(report
        .vendors
        .iter()
        .all(|v| v.override_warnings.is_empty()));
    install(&daemon, "cursor");
    let (output, report) = health(&daemon);
    assert!(output.status.success(), "{output:?}");
    let states: Vec<_> = report
        .vendors
        .iter()
        .map(|v| (v.vendor, v.health.clone()))
        .collect();
    assert_eq!(
        states,
        expected_health(&VENDORS.map(|(spelling, ..)| (hook_vendor(spelling), HealthState::Pass))),
        "{report:?}"
    );
    let second = probe_jobs(&report);
    assert_eq!(second.len(), VENDORS.len(), "{report:?}");
    for id in first.iter().chain(&second) {
        assert!(job_found(&daemon, id), "probe job {id} not recorded");
    }
    let mut all: Vec<_> = first.iter().chain(&second).collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 5, "each probe records its own job");
    let human = arcctl(&daemon, &["plugins", "health"]);
    assert!(human.status.success(), "{human:?}");
    let text = String::from_utf8(human.stdout).unwrap();
    for name in ["Claude Code", "Codex", "Cursor"] {
        assert!(
            text.contains(&format!("{name}: Pass · probe job ")),
            "{text}"
        );
    }
    assert_eq!(
        text.matches("  No later hook overrides ARC\n").count(),
        VENDORS.len(),
        "{text}"
    );
    assert_eq!(
        text.matches(": Not installed\n").count(),
        SWITCHABLE.len() - VENDORS.len(),
        "{text}"
    );
    assert!(!ran.exists(), "health ran the user's own hook");
    for shown in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(shown).contains(&script));
    }
    assert_eq!(
        fs::read_dir(tmpdir(&daemon)).unwrap().count(),
        0,
        "probe directory left"
    );
    daemon.stop();
}

/// Health never starts a daemon: with none running, every installed vendor
/// fails at the daemon step with a reason and a fix, nothing is probed and
/// the command exits non-zero. A project with no hooks is `not_installed`.
#[test]
fn health_without_a_running_daemon_fails_with_a_reason_and_runs_nothing() {
    let fixture = native::Fixture::with_binary(crate::plugins_daemon::daemon_binary());
    let home = fixture.root.join("home");
    fs::create_dir_all(&home).unwrap();
    let daemon = Daemon {
        process: None,
        fixture,
        home,
        path: "/usr/bin:/bin".into(),
    };
    for (vendor, ..) in VENDORS {
        install(&daemon, vendor);
    }
    let (output, report) = health(&daemon);
    assert!(!output.status.success(), "{output:?}");
    let installed: Vec<_> = VENDORS.map(|(spelling, ..)| hook_vendor(spelling)).into();
    assert_eq!(
        report.vendors.iter().map(|v| v.vendor).collect::<Vec<_>>(),
        SWITCHABLE
    );
    for vendor in &report.vendors {
        assert_eq!(vendor.probe_job_id, None);
        if !installed.contains(&vendor.vendor) {
            assert_eq!(vendor.health, HealthState::NotInstalled, "{vendor:?}");
            continue;
        }
        match &vendor.health {
            HealthState::Fail {
                failed_step,
                reason,
                fix,
            } => {
                assert_eq!(*failed_step, HealthStep::Daemon);
                assert!(
                    reason.starts_with("No ARC daemon is running at "),
                    "{reason}"
                );
                assert!(reason.contains(&daemon.fixture.socket.display().to_string()));
                assert!(!fix.is_empty());
            }
            other => panic!("{:?}: {other:?}", vendor.vendor),
        }
    }
    assert!(!daemon.fixture.socket.exists(), "health started a daemon");
    assert_eq!(
        fs::read_dir(tmpdir(&daemon)).unwrap().count(),
        0,
        "a probe ran"
    );
    let project = daemon.fixture.root.join("project");
    fs::create_dir_all(&project).unwrap();
    let project = project.to_str().unwrap();
    let output = arcctl(
        &daemon,
        &["plugins", "health", "--json", "--project", project],
    );
    assert!(output.status.success(), "{output:?}");
    let report: HealthReport = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.scope, HealthScope::Workspace);
    assert_eq!(report.vendors.len(), SWITCHABLE.len());
    assert!(report
        .vendors
        .iter()
        .all(|v| v.health == HealthState::NotInstalled));
}
