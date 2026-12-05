//! One health probe through an installed ARC hook (VND-012 item 1).
//!
//! The probe directory holds an offline `cargo` stub that only records its
//! run, and a working directory named `arc-health-probe`, which is the cwd
//! the probe job records. The event is the contract-derived PreToolUse
//! shape of each vendor (`tests/fixtures/agent_hooks/*-pre-tool-use.json`)
//! with fresh random session and tool-call ids, so a repeated probe is never
//! a duplicate delivery of an earlier one (docs/managed-exec.md). The
//! directory is removed on every exit path.
use arc_ipc::{
    jobs::{StatusRequest, StatusResult, OPERATION_JOB_STATUS},
    plugins::{health::HealthStep, VendorId},
};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const COMMAND: &str = crate::hooks::registry::hook_scan::PROBE_COMMAND;
/// A vendor hook answers within its own timeout; this bounds the probe's.
const HOOK_TIMEOUT: Duration = Duration::from_secs(30);
/// The managed command may wait for a Build permit behind other work.
const RUN_TIMEOUT: Duration = Duration::from_secs(120);
/// The daemon records the job before `hook-exec` exits; allow the read.
const RECORD_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);

type Failure = (HealthStep, String);

struct ProbeDir(PathBuf);

impl Drop for ProbeDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn random() -> Result<String, Failure> {
    arc_core::process_identity::random_job_id()
        .map_err(|_| (HealthStep::HookCommand, "cannot allocate probe ids".into()))
}

/// The contract-derived pre-execution event for `vendor` in `cwd`, from
/// its adapter; a vendor without one has no probe.
pub(super) fn event(vendor: VendorId, cwd: &Path, session: &str, tool: &str) -> Option<Value> {
    crate::hooks::Vendor::from_id(vendor)
        .adapter()
        .probe_event(cwd, session, tool)
}

/// ARC's `hook-exec` command in a vendor's PreToolUse response, if any.
pub(super) fn managed_command(vendor: VendorId, stdout: &[u8]) -> Result<String, String> {
    if stdout.iter().all(u8::is_ascii_whitespace) {
        return Err("the hook passed the probe command through unchanged".into());
    }
    let response: Value =
        serde_json::from_slice(stdout).map_err(|_| "the hook answered with invalid JSON")?;
    crate::hooks::Vendor::from_id(vendor)
        .adapter()
        .rewritten_command_pointer()
        .and_then(|pointer| response.pointer(pointer))
        .and_then(Value::as_str)
        .filter(|c| c.contains(" hook-exec ") && c.ends_with(&format!(" -- {COMMAND}")))
        .map(str::to_owned)
        .ok_or_else(|| "the hook did not return ARC's hook-exec command for the probe".into())
}

/// Wait for `child` up to `limit`; on timeout stop its process group.
fn wait(mut child: Child, limit: Duration) -> Result<std::process::ExitStatus, ()> {
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL),
            _ => {
                let group = i32::try_from(child.id()).unwrap_or(0);
                if group > 0 {
                    // SAFETY: kill has no memory preconditions; the group is
                    // the child's own (process_group(0) below).
                    unsafe { libc::kill(-group, libc::SIGKILL) };
                }
                let _ = child.wait();
                return Err(());
            }
        }
    }
}

fn shell(command: &str, cwd: &Path) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", command])
        .current_dir(cwd)
        .process_group(0);
    shell
}

fn recent(socket: &Path) -> Result<BTreeSet<String>, Failure> {
    let payload = json!(StatusRequest::Recent {});
    let value =
        crate::exec::transport::call(socket, OPERATION_JOB_STATUS, payload).map_err(|()| {
            (
                HealthStep::Daemon,
                "the daemon did not answer job status".into(),
            )
        })?;
    match serde_json::from_value::<StatusResult>(value) {
        Ok(StatusResult::Recent { jobs, .. }) => Ok(jobs
            .into_iter()
            .map(|j| j.job_id.as_str().to_owned())
            .collect()),
        _ => Err((
            HealthStep::Daemon,
            "the daemon gave an invalid job status".into(),
        )),
    }
}

/// The Guard grade's beforeShellExecution event in `cwd`.
fn guard_event(cwd: &Path, session: &str, tool: &str) -> Value {
    let cwd = cwd.to_string_lossy();
    json!({
        "conversation_id": session,
        "generation_id": tool,
        "hook_event_name": "beforeShellExecution",
        "tool_use_id": tool,
        "command": COMMAND,
        "cwd": cwd,
        "sandbox": false,
        "workspace_roots": [cwd],
    })
}

/// ARC's `exec` command named by a Guard denial, if any.
fn guard_command(stdout: &[u8]) -> Result<String, String> {
    let response: Value =
        serde_json::from_slice(stdout).map_err(|_| "the hook answered with invalid JSON")?;
    if response["permission"] != "deny" {
        return Err("the Guard allowed the probe: the daemon resolves Cursor to Observe, the Governor is paused, or it could not be asked".into());
    }
    response["agent_message"]
        .as_str()
        .and_then(|message| message.rsplit_once(crate::hooks::cursor::guard::REDIRECT))
        .map(|(_, managed)| managed)
        .filter(|c| c.contains(" exec -- ") && c.ends_with(&format!(" -- {COMMAND}")))
        .map(str::to_owned)
        .ok_or_else(|| "the Guard denial did not name ARC's exec command for the probe".into())
}

/// Probe one installed hook; the recorded job id on success.
pub(super) fn run(vendor: VendorId, hook: &str, socket: &Path) -> Result<String, Failure> {
    run_with(vendor, hook, socket, false)
}

/// Probe the installed Cursor Guard entry.
pub(super) fn run_guard(hook: &str, socket: &Path) -> Result<String, Failure> {
    run_with(VendorId::Cursor, hook, socket, true)
}

fn run_with(vendor: VendorId, hook: &str, socket: &Path, guard: bool) -> Result<String, Failure> {
    let root = std::env::temp_dir().join(format!("arc-health-{}", random()?));
    let setup = |_| {
        (
            HealthStep::HookCommand,
            "cannot prepare the probe directory".into(),
        )
    };
    fs::create_dir(&root).map_err(setup)?;
    let dir = ProbeDir(root);
    let (bin, work, runs) = (
        dir.0.join("bin"),
        dir.0.join("arc-health-probe"),
        dir.0.join("cargo-runs"),
    );
    fs::create_dir(&bin).map_err(setup)?;
    fs::create_dir(&work).map_err(setup)?;
    let stub = bin.join("cargo");
    let quoted = runs.to_string_lossy().replace('\'', "'\\''");
    fs::write(&stub, format!("#!/bin/sh\nprintf x >> '{quoted}'\n")).map_err(setup)?;
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).map_err(setup)?;

    // Execute path: the recorded command, the event on stdin.
    let input = dir.0.join("event.json");
    let output = dir.0.join("hook.out");
    let event = if guard {
        guard_event(&work, &random()?, &random()?)
    } else {
        event(vendor, &work, &random()?, &random()?).ok_or_else(|| {
            (
                HealthStep::HookCommand,
                "ARC has no health probe for this vendor's hook".to_string(),
            )
        })?
    };
    fs::write(&input, serde_json::to_vec(&event).unwrap_or_default()).map_err(setup)?;
    let files = (fs::File::open(&input), fs::File::create(&output));
    let (Ok(stdin), Ok(stdout)) = files else {
        return Err((
            HealthStep::HookCommand,
            "cannot prepare the probe directory".into(),
        ));
    };
    let child = shell(hook, &work)
        .stdin(stdin)
        .stdout(stdout)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| {
            (
                HealthStep::HookCommand,
                "the recorded hook command could not start".into(),
            )
        })?;
    match wait(child, HOOK_TIMEOUT) {
        Ok(status) if status.success() => {}
        Ok(status) => {
            return Err((
                HealthStep::HookCommand,
                format!("the hook command exited with {status}"),
            ))
        }
        Err(()) => {
            return Err((
                HealthStep::HookCommand,
                "the hook command did not answer".into(),
            ))
        }
    }
    let answer = fs::read(&output).unwrap_or_default();
    let managed = if guard {
        guard_command(&answer)
    } else {
        managed_command(vendor, &answer)
    }
    .map_err(|r| (HealthStep::ExecutePath, r))?;

    // Observe path: run the returned command against the running daemon.
    let before = recent(socket)?;
    let mut path = bin.into_os_string();
    if let Some(inherited) = std::env::var_os("PATH") {
        path.push(":");
        path.push(inherited);
    }
    let child = shell(&managed, &work)
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| {
            (
                HealthStep::ObservePath,
                "the returned command could not start".into(),
            )
        })?;
    let observed = |r: &str| (HealthStep::ObservePath, r.to_owned());
    match wait(child, RUN_TIMEOUT) {
        Ok(status) if status.success() => {}
        Ok(status) => {
            return Err(observed(&format!(
                "the returned command exited with {status}"
            )))
        }
        Err(()) => return Err(observed("the returned command did not finish")),
    }
    let stub_runs = fs::read(&runs).map_or(0, |bytes| bytes.len());
    if stub_runs != 1 {
        return Err(observed(&format!(
            "the cargo stub ran {stub_runs} times, not once"
        )));
    }
    let deadline = Instant::now() + RECORD_TIMEOUT;
    loop {
        let new: Vec<_> = recent(socket)?.difference(&before).cloned().collect();
        match new.as_slice() {
            [job] => return Ok(job.clone()),
            [] if Instant::now() < deadline => std::thread::sleep(POLL),
            [] => return Err(observed("the daemon recorded no job for the probe")),
            more => {
                return Err(observed(&format!(
                    "the daemon recorded {} new jobs, not exactly one",
                    more.len()
                )))
            }
        }
    }
}
