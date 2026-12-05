//! Lane A target (ADR-006 item 2, R-001 item 2): the Cursor Guard fallback
//! grade, `arcctl hooks install cursor --grade guard` and
//! `hooks run cursor --grade guard`, through the installed hook as Cursor's
//! shell runs it, built `arcctl`, a real resident daemon and offline stubs.
//! Every process runs with a cleared environment, a temporary HOME, an
//! explicit PATH and explicit socket and database paths; daemon and
//! fixture directory are removed on drop.
//!
//! Cursor documents beforeShellExecution's output `permission` allow |
//! deny with `agent_message`, and a nonzero exit other than 2 as fail-open
//! (https://cursor.com/docs/hooks, retrieved 2026-11-27).
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "guard_grade/install.rs"]
mod install;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;
#[path = "guard_grade/support.rs"]
mod support;

use plugins_daemon::Daemon;
use serde_json::{json, Value};
use std::{fs, os::unix::net::UnixListener, path::PathBuf, process::Stdio};
use support::*;

/// A daemon with the Guard installed, the offline `cargo` and the Cursor
/// `agent` at the recorded version, and a project directory.
struct Guarded {
    daemon: Daemon,
    stub: Stub,
    command: String,
    project: std::path::PathBuf,
}

fn guarded() -> Guarded {
    let daemon = Daemon::start();
    let stub = Stub::install(&daemon);
    cursor_agent(&daemon, true);
    let (_, command) = install_guard(&daemon);
    let project = daemon.fixture.root.join("project");
    fs::create_dir_all(&project).unwrap();
    Guarded {
        daemon,
        stub,
        command,
        project,
    }
}

impl Guarded {
    fn hook(&self, command: &str, extra: &[(&str, &str)]) -> HookOutput {
        let output = run_hook(
            &self.daemon,
            &self.command,
            &event(command, &self.project),
            extra,
        );
        HookOutput(output)
    }
    fn jobs(&self) -> String {
        sqlite(&self.daemon, "SELECT count(*) FROM jobs")
    }
}

struct HookOutput(std::process::Output);

impl HookOutput {
    fn json(&self) -> Value {
        response(&self.0)
    }
}

/// The managed command a denial names.
fn redirect(response: &Value) -> String {
    let message = response["agent_message"].as_str().unwrap();
    let (_, managed) = message
        .rsplit_once("Run exactly this command instead, unchanged: ")
        .unwrap_or_else(|| panic!("{response}"));
    managed.to_owned()
}

/// ADR-006 item 2, R-001 item 2: the installed Guard gives Cursor's
/// documented deny for governed local BUILD and TEST commands; the agent
/// message names exactly `<quoted absolute arcctl> exec -- <argv>`; the
/// original command starts zero times and no ARC job exists.
#[test]
fn adr_006_guard_denies_a_governed_build_with_zero_starts_and_names_the_managed_command() {
    let _serial = coordination::serial();
    let g = guarded();
    for (command, class) in [("cargo build", "BUILD"), ("cargo test --release", "TEST")] {
        let response = g.hook(command, &[]).json();
        assert_eq!(response["permission"], "deny", "{command}: {response}");
        assert_eq!(
            redirect(&response),
            format!("{} exec -- {command}", quoted_arcctl()),
            "{response}"
        );
        let user = response["user_message"].as_str().unwrap();
        assert!(user.contains(&format!("this {class} command")), "{user}");
        assert_eq!(response.as_object().unwrap().len(), 3, "{response}");
    }
    assert_eq!(g.stub.count(), 0);
    assert_eq!(g.jobs(), "0");
}

/// ADR-006 item 2, R-001 item 2: the redirected command passes the Guard
/// as already managed, waits while another job holds the Build permit,
/// then runs exactly once with the argv, cwd, environment, streams and exit
/// status of a direct run (plus only `arcctl exec`'s documented lineage
/// variable and queue notice); every permit is released afterwards.
#[test]
fn adr_006_guard_redirect_waits_on_a_held_build_permit_then_runs_once_unchanged() {
    let _serial = coordination::serial();
    let g = guarded();
    let managed = redirect(&g.hook("cargo build", &[]).json());
    assert_eq!(g.hook(&managed, &[]).json(), json!({"permission": "allow"}));

    // The direct run, without ARC, in the vendor's shell.
    let direct = g.daemon.output(
        &mut vendor_shell(&g.daemon, &g.project, "cargo build"),
        "direct",
    );
    let expected = g
        .stub
        .last(direct.stdout, direct.stderr, direct.status.code());
    assert_eq!(g.stub.count(), 1);

    // An independent managed build holds the only Build permit.
    let ready = g.daemon.fixture.root.join("hold-ready");
    let release = g.daemon.fixture.root.join("hold-release");
    let mut holder = vendor_shell(
        &g.daemon,
        &g.project,
        &format!("{} exec -- cargo build", quoted_arcctl()),
    );
    holder
        .env("HOLD_READY", &ready)
        .env("HOLD_UNTIL", &release)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut holder = child_watchdog::Owned::spawn(&mut holder).unwrap();
    eventually("the holder has its permit", || ready.exists());

    let out = g.daemon.fixture.root.join("managed.out");
    let err = g.daemon.fixture.root.join("managed.err");
    let mut run = vendor_shell(&g.daemon, &g.project, &managed);
    run.stdout(fs::File::create(&out).unwrap())
        .stderr(fs::File::create(&err).unwrap());
    let mut run = child_watchdog::Owned::spawn(&mut run).unwrap();
    eventually("the redirected build is queued behind the holder", || {
        sqlite(
            &g.daemon,
            "SELECT count(*) FROM traffic_entries WHERE state='QUEUED'",
        ) == "1"
    });
    assert_eq!(g.stub.count(), 1, "the redirected build waits");
    fs::write(&release, "").unwrap();
    assert!(holder.wait("permit holder").unwrap().success());
    let status = run.wait("redirected build").unwrap();
    assert_eq!(g.stub.count(), 2, "exactly one start");
    // `arcctl exec`'s documented additions, and nothing else: the lineage
    // claim in the child environment and the queue notice on stderr.
    let stderr = fs::read_to_string(&err).unwrap();
    let (notice, child) = stderr.split_once("stub-err\n").expect("child stderr");
    assert!(child.is_empty() || !child.contains("stub"), "{stderr}");
    assert!(
        notice.starts_with("QUEUED\n") && notice.contains("\nReference: "),
        "{stderr}"
    );
    let mut ran = g.stub.last(
        fs::read(&out).unwrap(),
        b"stub-err\n".to_vec(),
        status.code(),
    );
    let lineage = ran
        .env
        .remove("ARC_TRAFFIC_LINEAGE")
        .expect("lineage claim");
    assert!(
        lineage.len() == 64 && lineage.bytes().all(|b| b.is_ascii_hexdigit()),
        "{lineage}"
    );
    assert_eq!(ran, expected);
    assert_eq!(
        sqlite(
            &g.daemon,
            "SELECT count(*)||'|'||sum(state='RELEASED' AND released_at IS NOT NULL) FROM permits"
        ),
        "2|2",
        "every permit released"
    );
}

/// ADR-006 item 2, R-001 item 2, D2: each allow case gives Cursor's
/// documented allow with the command unchanged, starts nothing and records
/// nothing: already-managed `arcctl exec`, an UNKNOWN command, a compound
/// whose exact argv cannot be named, a remote command, ARC's disable
/// variable, the Governor paused, Cursor resolved to Observe, Cursor
/// switched OFF (Cursor's documented fail-open exit), an unreachable
/// daemon and a non-negotiating peer. Restoring each state restores the
/// deny, so every case is observed against a live Guard.
#[test]
fn adr_006_guard_allows_every_d2_case_unchanged_and_starts_nothing() {
    let _serial = coordination::serial();
    let mut g = guarded();
    let allow = json!({"permission": "allow"});
    let denied = |g: &Guarded| g.hook("cargo build", &[]).json()["permission"] == "deny";
    for command in [
        format!("{} exec -- cargo build", quoted_arcctl()),
        "arcctl exec -- cargo test".to_owned(),
        "echo hello".to_owned(),
        "cargo build && cargo test".to_owned(),
        "gh workflow run build.yml".to_owned(),
    ] {
        assert_eq!(g.hook(&command, &[]).json(), allow, "{command}");
    }
    assert_eq!(
        g.hook("cargo build", &[("ARC_HOOKS_CURSOR_DISABLED", "1")])
            .json(),
        allow
    );

    arcctl(&g.daemon, &["daemon", "pause"]);
    assert_eq!(g.hook("cargo build", &[]).json(), allow, "Governor paused");
    arcctl(&g.daemon, &["daemon", "resume"]);
    assert!(denied(&g));

    cursor_agent(&g.daemon, false);
    assert_eq!(
        g.hook("cargo build", &[]).json(),
        allow,
        "Cursor resolves to Observe"
    );
    cursor_agent(&g.daemon, true);
    assert!(denied(&g));

    arcctl(&g.daemon, &["plugins", "disable", "cursor"]);
    let off = g.hook("cargo build", &[]).0;
    assert_eq!(off.status.code(), Some(1), "documented fail-open: {off:?}");
    assert!(off.stdout.is_empty() && off.stderr.is_empty(), "{off:?}");
    arcctl(&g.daemon, &["plugins", "enable", "cursor"]);
    assert!(denied(&g));
    assert_eq!((g.stub.count(), g.jobs()), (0, "0".to_owned()));

    g.daemon.stop();
    let _ = fs::remove_file(&g.daemon.fixture.socket);
    assert_eq!(
        g.hook("cargo build", &[]).json(),
        allow,
        "unreachable daemon"
    );
    let peer = UnixListener::bind(&g.daemon.fixture.socket).unwrap();
    peer.set_nonblocking(true).unwrap();
    assert_eq!(
        g.hook("cargo build", &[]).json(),
        allow,
        "non-negotiating peer"
    );
    assert!(
        peer.accept().is_err(),
        "nothing is sent to a peer without the advertisement"
    );
    assert_eq!(g.stub.count(), 0);
}

/// A temporary HOME with an explicit PATH and explicit, absent daemon socket
/// and database paths: the local install never needs a daemon. Removed on
/// drop.
struct Fixture {
    root: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "arc-seam-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        Self { root, home }
    }

    /// Built `arcctl` with a cleared environment, run in HOME.
    fn arcctl(&self, args: &[&str]) -> std::process::Output {
        let mut path = self.root.join("bin").into_os_string();
        path.push(":/usr/bin:/bin");
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .args(args)
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", path)
            .env(arc_core::ARC_SOCKET_PATH, self.root.join("absent.sock"))
            .env(arc_core::ARC_DB_PATH, self.root.join("absent.sqlite3"))
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        child_watchdog::output(&mut command, "arcctl").unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Contract D1 seam: the default Cursor install (no `--grade`) writes only
/// the ARC `preToolUse` rewrite entry and no `beforeShellExecution` entry.
#[test]
fn seam_default_cursor_install_writes_only_the_pre_tool_use_rewrite_entry() {
    let fixture = Fixture::new();
    let output = fixture.arcctl(&["hooks", "install", "cursor", "--scope", "user"]);
    assert!(output.status.success(), "{output:?}");
    let settings = fixture.home.join(".cursor/hooks.json");
    let value: Value = serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    let hooks = value["hooks"].as_object().unwrap();
    assert_eq!(hooks.keys().collect::<Vec<_>>(), ["preToolUse"], "{value}");
    let entries = hooks["preToolUse"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{value}");
    assert_eq!(
        entries[0]["command"],
        format!(
            "'{}' hooks run cursor # ARC_CURSOR_HOOK_V1",
            env!("CARGO_BIN_EXE_arcctl")
        ),
        "{value}"
    );
}
