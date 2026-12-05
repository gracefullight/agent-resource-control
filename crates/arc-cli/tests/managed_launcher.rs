//! Lane A target (ADR-006 item 3, R-001 item 3): the Managed Launcher,
//! `arcctl launch <vendor> -- <agent argv>`. Built `arcctl` and a real
//! daemon run with a cleared environment, a temporary HOME, an explicit
//! PATH and explicit socket and database paths; the fixture is removed on
//! drop. The agent is an offline fixture on that PATH.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "managed_launcher/agent.rs"]
mod launch;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;

use launch::{eventually, finish, intervals, sqlite, sqlite_file, Agent, ARGV};
use plugins_daemon::Daemon;
use serde_json::{json, Value};
use std::{fs, os::unix::process::ExitStatusExt, path::Path};

/// A real daemon on the Meter's 1 s active cadence (the policy's fixture
/// switch), otherwise exactly `Daemon::start`.
fn daemon() -> Daemon {
    let fixture = native::Fixture::with_binary(plugins_daemon::daemon_binary());
    let home = fixture.root.join("home");
    let bin = fixture.root.join("bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let mut path = bin.into_os_string();
    path.push(":/usr/bin:/bin");
    let mut daemon = Daemon {
        process: None,
        fixture,
        home,
        path,
    };
    let mut command = daemon.daemon_command();
    command.env("ARC_METER_ACTIVE_1S", "1");
    let mut process = native::OwnedChild::new(command.spawn().unwrap());
    daemon.fixture.wait_for(&mut process, "arc-daemon ready.");
    daemon.process = Some(process);
    daemon
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// `arcctl meter summary --by vendor --json` over `[from, now + 1 min)`.
fn vendor_summary(daemon: &Daemon, cwd: &Path, from: u64) -> Value {
    let mut command = daemon.arcctl(cwd);
    let to = (now_ms() + 60_000).to_string();
    command.args([
        "meter",
        "summary",
        "--by",
        "vendor",
        "--from",
        &from.to_string(),
        "--to",
        &to,
        "--bucket",
        "hour",
        "--json",
    ]);
    let output = daemon.output(&mut command, "arcctl meter summary --by vendor");
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The tree-sampled local CPU of `vendor`'s job group, once measured.
fn vendor_cpu(summary: &Value, vendor: &str) -> Option<f64> {
    let group = summary["groups"]
        .as_array()?
        .iter()
        .find(|group| group["vendor"] == vendor)?;
    let cpu = &group["local"]["cpu_core_seconds"];
    (cpu["tree_sampled_jobs"].as_u64()? >= 1)
        .then(|| cpu["value"].as_f64())
        .flatten()
        .filter(|value| *value > 0.0)
}

/// The native-attribution CPU counted Proven under `vendor`, once measured.
fn proven_cpu(summary: &Value, vendor: &str) -> Option<f64> {
    summary["attribution"]["proven"]
        .as_array()?
        .iter()
        .find(|group| group["vendor"] == vendor)?["cpu_core_seconds"]["value"]
        .as_f64()
        .filter(|value| *value > 0.0)
}

/// Seam: `arcctl meter summary --by vendor --json` answers from a real
/// daemon, and a database without jobs attributes nothing to any vendor.
#[test]
fn seam_meter_summary_by_vendor_reports_no_group_without_a_job() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    let mut command = daemon.arcctl(&daemon.home);
    command.args([
        "meter", "summary", "--by", "vendor", "--from", "0", "--to", "3600000", "--bucket", "hour",
        "--json",
    ]);
    let output = daemon.output(&mut command, "arcctl meter summary --by vendor");
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["query"],
        json!({"by":"vendor","from_ms":0,"to_ms":3600000,"bucket":"hour"})
    );
    assert_eq!(value["groups"], json!([]), "{value}");
}

/// R-001 item 3, ADR-006 item 3: `arcctl launch cursor -- cursor-agent`
/// spawns the fixture agent exactly once with its argv, cwd, environment
/// and stdio unchanged (compared with a direct run in the same
/// environment). While its CPU-burning child runs, the launch is one
/// RUNNING lifecycle-only job (UNKNOWN, never a governed class or permit)
/// recorded under the declared vendor with a session key, and
/// `arcctl meter summary --by vendor --json` groups its tree-sampled CPU
/// under that vendor and counts the tree Proven to it in the native
/// attribution section; SQLite shows the launch row as that lifecycle root
/// (its verified child is the agent) and the interval store holds the
/// vendor's Proven CPU. An inner `arcctl exec -- cargo build` in its tree is
/// admitted and runs once; the agent's exit status 3 is the launcher's;
/// and the session is recorded opened, then closed, with audit rows,
/// under the job row's own session key.
#[test]
fn r_001_launcher_runs_the_agent_once_under_the_declared_vendor_and_records_the_session() {
    let _serial = coordination::serial();
    let mut daemon = daemon();
    let agent = Agent::install(&daemon);
    let project = daemon.fixture.root.join("project");
    fs::create_dir_all(&project).unwrap();
    agent.baseline(&daemon, &project);
    let from = now_ms() - 60_000;

    let launcher = agent.launch(&daemon, "cursor", &project);
    agent.pid("burner.pid");
    let agent_pid = agent.pid("agent.pid");
    let running = eventually("the launch job RUNNING under cursor", || {
        let row = sqlite(&daemon, "SELECT job_class||'|'||state||'|'||length(session_key) FROM jobs WHERE vendor='cursor'");
        (!row.is_empty()).then_some(row)
    });
    assert_eq!(running, "UNKNOWN|RUNNING|64", "lifecycle-only: {running}");
    assert_eq!(sqlite(&daemon, "SELECT count(*) FROM permits"), "0");
    // Observed state only: the vendor group's tree-sampled CPU.
    let cpu = eventually("tree-sampled CPU under the cursor group", || {
        vendor_cpu(&vendor_summary(&daemon, &project, from), "cursor")
    });
    assert!(cpu > 0.0);
    // The burner's CPU is Proven to the declared vendor: ARC spawned the
    // tree and holds its verified identity (vendor as declared by the user).
    let proven = eventually("the launched tree Proven under cursor", || {
        proven_cpu(&vendor_summary(&daemon, &project, from), "cursor")
    });
    assert!(proven > 0.0);
    let root = sqlite(
        &daemon,
        "SELECT j.job_class||'|'||l.classification_uncertainty||'|'||(l.child_verified_at_ms IS NOT NULL)
           ||'|'||coalesce(j.hook_overhead_ms,'none')||'|'||l.child_pid||'|'
           ||(SELECT count(*) FROM traffic_entries t WHERE t.job_id=j.id)
         FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id WHERE j.vendor='cursor'",
    );
    assert_eq!(root, format!("UNKNOWN|OBSERVE|1|none|{agent_pid}|0"));
    let stored = sqlite_file(
        &daemon,
        &intervals(&daemon),
        "SELECT count(*) FROM attribution_interval_cpu
         WHERE confidence='proven' AND vendor='cursor' AND cpu_core_seconds>0",
    );
    assert_ne!(stored, "0", "no Proven cursor interval stored");

    fs::write(agent.dir.join("release"), "").unwrap();
    let status = finish(launcher);
    assert_eq!(status.code(), Some(3), "{status:?}");

    // Exactly one start, with argv, cwd, environment and stdio unchanged.
    assert_eq!(agent.read("starts"), "start\n");
    let words: String = ARGV.iter().map(|word| format!("[{word}]\n")).collect();
    assert_eq!(agent.read("argv"), words);
    assert_eq!(agent.read("argv"), agent.read("argv.baseline"));
    assert_eq!(agent.read("cwd"), agent.read("cwd.baseline"));
    assert_eq!(agent.env("env"), agent.env("env.baseline"));
    assert_eq!(agent.read("stdin"), "agent-in\n");
    assert_eq!(agent.read("launch.out"), "agent-out\n");
    assert!(
        agent.read("launch.err").starts_with("agent-err\n"),
        "{}",
        agent.read("launch.err")
    );

    // The inner build was admitted on its own BUILD record and ran once.
    assert_eq!(agent.read("cargo-starts"), "build\n");
    assert_eq!(
        agent.read("inner.status"),
        "7\n",
        "{}",
        agent.read("inner.err")
    );
    let inner = sqlite(
        &daemon,
        "SELECT count(*) FROM jobs WHERE job_class='BUILD' AND vendor IS NULL AND exit_code=7",
    );
    assert_eq!(inner, "1");

    // Opened, then closed, with the job row's session key.
    let key = sqlite(
        &daemon,
        "SELECT session_key FROM jobs WHERE vendor='cursor'",
    );
    let sessions = eventually("session opened and closed audit rows", || {
        let rows = sqlite(&daemon, "SELECT event_type||'|'||coalesce(entity_id,'')||'|'||coalesce(payload_redacted_json,'') FROM audit_events WHERE event_type LIKE 'session.%' ORDER BY created_at, rowid");
        (rows.lines().count() >= 2).then_some(rows)
    });
    let events: Vec<&str> = sessions
        .lines()
        .map(|row| row.split('|').next().unwrap())
        .collect();
    assert_eq!(events, ["session.opened", "session.closed"], "{sessions}");
    assert!(
        sessions.lines().all(|row| row.contains(&key)),
        "{key}: {sessions}"
    );
    daemon.stop();
}

/// R-001 item 3: a signal sent to the launcher reaches the agent, and the
/// launcher ends with that same signal status.
#[test]
fn r_001_launcher_forwards_a_signal_and_preserves_the_signal_status() {
    let _serial = coordination::serial();
    let mut daemon = daemon();
    let agent = Agent::install(&daemon);
    fs::write(agent.dir.join("sleep"), "").unwrap();
    let launcher = agent.launch(&daemon, "codex", &daemon.home);
    let pid = agent.pid("agent.pid");
    // SAFETY: kill has no memory preconditions; the pid is our launcher.
    assert_eq!(
        unsafe { libc::kill(launcher.child.id() as i32, libc::SIGTERM) },
        0
    );
    let status = finish(launcher);
    assert_eq!(status.signal(), Some(libc::SIGTERM), "{status:?}");
    // SAFETY: probing with signal 0 only checks existence.
    let gone = || (unsafe { libc::kill(pid, 0) } != 0).then_some(());
    eventually("the agent ended with the forwarded signal", gone);
    assert_eq!(agent.read("starts"), "start\n");
    let codex = sqlite(
        &daemon,
        "SELECT count(*) FROM jobs WHERE vendor_codex='codex'",
    );
    assert_eq!(codex, "1");
    eventually("the session closed after the signal", || {
        (sqlite(
            &daemon,
            "SELECT count(*) FROM audit_events WHERE event_type='session.closed'",
        ) == "1")
            .then_some(())
    });
    daemon.stop();
}

/// R-001 item 3: an unknown vendor is refused with the valid names and
/// nothing is started.
#[test]
fn r_001_launcher_refuses_an_unknown_vendor_with_the_valid_list() {
    let _serial = coordination::serial();
    let mut daemon = Daemon::start();
    let agent = Agent::install(&daemon);
    let status = finish(agent.launch(&daemon, "kiro-cli", &daemon.home));
    assert_eq!(status.code(), Some(2), "{status:?}");
    let stderr = agent.read("launch.err");
    let mut names = vec!["claude".to_owned()];
    names.extend(arc_ipc::plugins::VendorId::ALL.map(|id| id.as_str().to_owned()));
    assert!(
        stderr.contains(&format!(
            "'kiro-cli' is not a vendor ARC launches; valid names: {}. Nothing was started.",
            names.join(", ")
        )),
        "{stderr}"
    );
    assert_eq!(agent.read("starts"), "");
    assert_eq!(sqlite(&daemon, "SELECT count(*) FROM jobs"), "0");
    daemon.stop();
}

/// R-001 item 3, D3: with the daemon unreachable the agent still starts
/// exactly once and its exit status is the launcher's (fail-open).
#[test]
fn r_001_launcher_spawns_once_when_the_daemon_is_unreachable() {
    let _serial = coordination::serial();
    let mut daemon = Daemon::start();
    daemon.stop();
    let _ = fs::remove_file(&daemon.fixture.socket);
    let agent = Agent::install(&daemon);
    fs::write(agent.dir.join("release"), "").unwrap();
    let status = finish(agent.launch(&daemon, "claude", &daemon.home));
    assert_eq!(status.code(), Some(3), "{status:?}");
    assert_eq!(agent.read("starts"), "start\n");
    assert_eq!(agent.read("launch.out"), "agent-out\n");
    let stderr = agent.read("launch.err");
    assert_eq!(stderr.matches("agent-err\n").count(), 1, "{stderr}");
}
