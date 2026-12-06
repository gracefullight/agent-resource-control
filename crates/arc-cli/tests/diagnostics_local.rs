//! Phase 4 closeout Lane C: `diagnostics.local` (SRS 15.5 L2155) through
//! built `arcctl` and a real daemon: default ON at revision 0 on the
//! existing switch route with compare-and-set, and the bounded, rotated,
//! redacted local diagnostics log kept while ON and not written while OFF.
//! Contract: `.arc-verify/phase-4-closeout/contract.md`.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use policy_daemon::{Mode, PolicyDaemon};
use serde_json::json;

const KEY: &str = "diagnostics.local";

/// Wave-1 seam (SRS 15.5 L2155 item 1): the switch reads ON at revision 0
/// and each compare-and-set change writes exactly one `policy.changed` row;
/// a no-op set writes none.
#[test]
fn seam_the_switch_defaults_on_and_each_change_writes_one_policy_changed_row() {
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    assert_eq!(
        daemon.json(&["switch", "get", KEY]),
        json!({"key": KEY, "enabled": true, "revision": 0})
    );
    let off = daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(
        (&off["switch"]["enabled"], &off["switch"]["revision"]),
        (&json!(false), &json!(1)),
        "{off}"
    );
    assert_eq!(
        daemon.policy_changes(KEY),
        [json!({"before": 1, "after": 0})]
    );
    let again = daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(again["switch"]["revision"], 1, "{again}");
    assert_eq!(daemon.policy_changes(KEY).len(), 1);
    let on = daemon.json(&["switch", "set", KEY, "on"]);
    assert_eq!(on["switch"]["enabled"], true, "{on}");
    assert_eq!(
        daemon.policy_changes(KEY),
        [
            json!({"before": 1, "after": 0}),
            json!({"before": 0, "after": 1})
        ]
    );
}

/// The kept-entry and rotation scenarios: an installed Codex package (built
/// `arcctl plugins install codex --scope user` into the fixture HOME) and a
/// pinned trusted-key file, so a `plugins update` of an unsigned package is
/// refused with `signature_missing` and recorded by the daemon as one
/// `security.denied` row whose free-text `subject` is the signature path
/// the test chose.
struct Refusals {
    daemon: PolicyDaemon,
    keys: std::path::PathBuf,
}

/// A planted environment secret given to the daemon and to every arcctl.
const PLANTED_ENV: (&str, &str) = ("ARC_FIXTURE_TOKEN", "planted-env-secret-value");

impl Refusals {
    fn start(max_bytes: Option<&str>) -> Self {
        let mut daemon =
            PolicyDaemon::prepare(Mode::Production).with_env(PLANTED_ENV.0, PLANTED_ENV.1);
        if let Some(max) = max_bytes {
            daemon = daemon.with_env("ARC_DIAGNOSTICS_LOG_MAX_BYTES", max);
        }
        let daemon = daemon.start();
        let installed = daemon.arcctl(&["plugins", "install", "codex", "--scope", "user"]);
        assert!(installed.status.success(), "{installed:?}");
        let keys = daemon.fixture.root.join("trusted-keys.json");
        let public = ed25519_dalek::SigningKey::from_bytes(&[7; 32]).verifying_key();
        let hex: String = public
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let pinned = json!({"format_version": 1, "keys": [
            {"key_id": "arc-diagnostics-fixture", "algorithm": "ed25519", "public_key": hex}
        ]});
        std::fs::write(&keys, pinned.to_string()).unwrap();
        Self { daemon, keys }
    }

    /// One refused update of the unsigned package `package`.
    fn refuse(&self, package: &std::path::Path) {
        std::fs::create_dir_all(package).unwrap();
        let mut command = self.daemon.arcctl_command(&[
            "plugins",
            "update",
            "codex",
            "--package",
            package.to_str().unwrap(),
            "--trusted-keys",
            self.keys.to_str().unwrap(),
            "--scope",
            "user",
        ]);
        command.env(PLANTED_ENV.0, PLANTED_ENV.1);
        let output = child_watchdog::output(&mut command, "arcctl plugins update").unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("(signature_missing)"), "{stderr}");
        assert!(
            stderr.contains("The refusal was recorded by the ARC daemon as security.denied."),
            "{stderr}"
        );
    }

    /// The daemon's `security.denied` rows of `plugins update`.
    fn denials(&self) -> usize {
        self.daemon.rows(
            "SELECT count(*) AS n FROM audit_events WHERE event_type='security.denied'
                 AND json_extract(payload_redacted_json,'$.operation')='plugins.update.v1'",
        )[0]["n"]
            .as_u64()
            .unwrap() as usize
    }

    fn directory(&self) -> std::path::PathBuf {
        self.daemon.fixture.root.join("diagnostics")
    }

    /// The current log file's bytes (empty when absent).
    fn log(&self) -> Vec<u8> {
        std::fs::read(self.directory().join("local.jsonl")).unwrap_or_default()
    }

    fn lines(&self) -> Vec<serde_json::Value> {
        String::from_utf8(self.log())
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

/// SRS 15.5 L2155 item 1: compare-and-set on the switch route. A set whose
/// expected revision is stale is refused as `REVISION_CONFLICT` with the
/// daemon's committed value, changes nothing and writes no `policy.changed`
/// row.
#[test]
fn diagnostics_local_refuses_a_stale_revision_and_writes_no_policy_changed_row() {
    use arc_ipc::governor::{
        GovernorConflictReason, GovernorMutationResult, GovernorSwitchKey,
        SetGovernorSwitchRequest, OPERATION_SET_SWITCH,
    };
    let _serial = coordination::serial();
    let daemon = PolicyDaemon::prepare(Mode::Production).start();
    let off = daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(off["switch"]["revision"], 1, "{off}");
    let stale = SetGovernorSwitchRequest {
        key: GovernorSwitchKey::LocalDiagnostics,
        enabled: true,
        expected_revision: 0,
        mutation_id: format!("0-{:032x}", 0xd1a6u32),
    };
    let mut stream = std::os::unix::net::UnixStream::connect(&daemon.fixture.socket).unwrap();
    let mut request = arc_ipc::Request::new("diagnostics-stale-cas", OPERATION_SET_SWITCH);
    request.payload = serde_json::to_value(&stale).unwrap();
    let reply = arc_ipc::exchange(&mut stream, &request).unwrap();
    assert_eq!(reply.status, arc_ipc::STATUS_OK, "{reply:?}");
    let result: GovernorMutationResult = serde_json::from_value(reply.result.unwrap()).unwrap();
    match result {
        GovernorMutationResult::Conflict { switch, reason, .. } => {
            assert_eq!(reason, GovernorConflictReason::RevisionConflict);
            assert_eq!((switch.enabled, switch.revision), (false, 1));
        }
        other => panic!("a stale revision was not refused: {other:?}"),
    }
    let read = daemon.json(&["switch", "get", KEY]);
    assert_eq!(
        (&read["enabled"], &read["revision"]),
        (&json!(false), &json!(1)),
        "{read}"
    );
    assert_eq!(
        daemon.policy_changes(KEY),
        [json!({"before": 1, "after": 0})]
    );
}

/// SRS 15.5 L2155 item 2: while ON an induced refusal writes exactly one
/// redacted entry in `<data dir>/diagnostics/local.jsonl`; the planted home
/// path, `TOKEN=` value, credentialed userinfo and environment secret never
/// appear in the file bytes. After OFF the same refusal is still recorded
/// by the daemon but adds no byte to the log.
#[test]
fn diagnostics_local_keeps_one_redacted_entry_while_on_and_none_after_off() {
    let _serial = coordination::serial();
    let fixture = Refusals::start(None);
    let home = fixture.daemon.home.clone();
    let package = home
        .join("alice:planted-url-password@example.invalid")
        .join("TOKEN=planted-token-value")
        .join("pkg");
    let (denials, before) = (fixture.denials(), fixture.lines().len());
    fixture.refuse(&package);
    assert_eq!(fixture.denials(), denials + 1);
    let lines = fixture.lines();
    assert_eq!(lines.len(), before + 1, "{lines:?}");
    let entry = lines.last().unwrap();
    assert_eq!(entry["schema_version"], 1, "{entry}");
    assert_eq!(entry["event"], "security.denied", "{entry}");
    assert_eq!(entry["severity"], "WARN", "{entry}");
    assert_eq!(entry["entity"], "codex", "{entry}");
    assert_eq!(entry["detail"]["check"], "signature_missing", "{entry}");
    assert_eq!(entry["detail"]["error"], "UNTRUSTED_ADAPTER", "{entry}");
    assert_eq!(
        entry["detail"]["subject"], "~/[redacted]@example.invalid/TOKEN=[redacted]",
        "{entry}"
    );
    let bytes = fixture.log();
    let text = String::from_utf8_lossy(&bytes);
    for planted in [
        home.to_str().unwrap(),
        "planted-url-password",
        "planted-token-value",
        PLANTED_ENV.1,
    ] {
        assert!(!text.contains(planted), "{planted} leaked: {text}");
    }
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &std::fs::metadata(fixture.directory().join("local.jsonl"))
            .unwrap()
            .permissions(),
    );
    assert_eq!(mode & 0o777, 0o600);

    let off = fixture.daemon.json(&["switch", "set", KEY, "off"]);
    assert_eq!(off["switch"]["enabled"], false, "{off}");
    fixture.refuse(&package);
    assert_eq!(
        fixture.denials(),
        denials + 2,
        "the refusal itself is still recorded"
    );
    assert_eq!(fixture.log(), bytes, "no entry is written while OFF");
}

/// SRS 15.5 L2155 item 2: the log is bounded by rotation. With the explicit
/// per-file bound at its minimum (2048 bytes), 30 refusals rotate the log:
/// exactly `local.jsonl`, `local.1.jsonl` and `local.2.jsonl` remain, no
/// file exceeds the bound, the oldest entries were dropped and the newest
/// refusal is the last line of the current file.
#[test]
fn diagnostics_local_log_is_bounded_by_rotation() {
    const MAX: u64 = 2048;
    const REFUSALS: usize = 30;
    let _serial = coordination::serial();
    let fixture = Refusals::start(Some(&MAX.to_string()));
    for index in 0..REFUSALS {
        fixture.refuse(&fixture.daemon.home.join(format!("pkg-{index:02}")));
    }
    let directory = fixture.directory();
    let mut names: Vec<String> = std::fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["local.1.jsonl", "local.2.jsonl", "local.jsonl"]);
    let mut kept = 0;
    for name in &names {
        let bytes = std::fs::read(directory.join(name)).unwrap();
        assert!(bytes.len() as u64 <= MAX, "{name}: {} bytes", bytes.len());
        kept += bytes.iter().filter(|&&b| b == b'\n').count();
    }
    assert!(kept < REFUSALS, "rotation dropped no entry: {kept}");
    let last = fixture.lines().pop().unwrap();
    assert_eq!(
        last["detail"]["subject"],
        format!("~/pkg-{:02}.arc-manifest.json.sig", REFUSALS - 1)
    );
}
