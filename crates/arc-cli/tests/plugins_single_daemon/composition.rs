//! VND-006 item 1: the Claude Code, Codex and Cursor hooks installed by built
//! `arcctl hooks install` into one temporary HOME all reach one daemon.
//!
//! Patterns copied from `tests/binary/hooks_install.rs` and the arc-daemon
//! installed-hook journeys (not shared with them). The recorded vendor
//! payloads stand for the vendors; no live vendor session is run or claimed.
//! `cargo` is an offline `/bin/sh` stub that records each start.
use crate::{child_watchdog, instrumentation, plugins_daemon::Daemon};
use arc_ipc::jobs::{StatusRequest, StatusResult, OPERATION_JOB_STATUS};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{FileTypeExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

#[derive(Clone, Copy, Debug)]
pub enum Vendor {
    Claude,
    Codex,
    Cursor,
}

pub const VENDORS: [Vendor; 3] = [Vendor::Claude, Vendor::Codex, Vendor::Cursor];

impl Vendor {
    fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
        }
    }

    /// Install through built `arcctl` and return the installed hook command.
    pub fn install(self, daemon: &Daemon, project: &Path) -> String {
        let mut install = daemon.arcctl(project);
        install.args(["hooks", "install", self.name(), "--scope", "user"]);
        let output = daemon.output(&mut install, "arcctl hooks install");
        assert!(output.status.success(), "{self:?}: {output:?}");
        let (file, list) = match self {
            Self::Claude => (".claude/settings.json", "PreToolUse"),
            Self::Codex => (".codex/hooks.json", "PreToolUse"),
            Self::Cursor => (".cursor/hooks.json", "preToolUse"),
        };
        let settings: Value =
            serde_json::from_slice(&fs::read(daemon.home.join(file)).unwrap()).unwrap();
        let entries = settings["hooks"][list].as_array().unwrap();
        assert_eq!(entries.len(), 1, "{self:?}: {settings}");
        let command = match self {
            Self::Claude | Self::Codex => &entries[0]["hooks"][0]["command"],
            Self::Cursor => &entries[0]["command"],
        };
        command.as_str().unwrap().to_owned()
    }

    /// The vendor's recorded PreToolUse event for `cargo build`, re-addressed
    /// to the fixture project.
    pub fn event(self, project: &Path) -> Value {
        let mut event: Value = match self {
            Self::Claude => serde_json::from_str(include_str!(
                "../fixtures/agent_hooks/claude-recorded-2.1.327-cargo-build.json"
            ))
            .unwrap(),
            Self::Cursor => serde_json::from_str(include_str!(
                "../fixtures/agent_hooks/cursor/recorded/preToolUse-cargo-build-rewrite.json"
            ))
            .unwrap(),
            Self::Codex => json!({
                "session_id": "codex-session-vnd-006", "turn_id": "turn-vnd-006",
                "tool_use_id": "codex-tool-vnd-006", "cwd": project,
                "hook_event_name": "PreToolUse", "permission_mode": "default",
                "tool_name": "Bash",
                "tool_input": {"command": "cargo build", "workdir": project}
            }),
        };
        event["cwd"] = json!(project);
        if let Self::Cursor = self {
            event["workspace_roots"] = json!([project]);
        }
        event
    }

    /// The command the installed hook returns for `event`: only the command
    /// is replaced, by the managed `hook-exec` route.
    pub fn returned_command(self, reply: &Value, event: &Value) -> String {
        let updated = match self {
            Self::Claude | Self::Codex => &reply["hookSpecificOutput"]["updatedInput"],
            Self::Cursor => &reply["updated_input"],
        };
        let mut restored = updated.clone();
        let command = restored["command"].as_str().unwrap().to_owned();
        restored["command"] = event["tool_input"]["command"].clone();
        assert_eq!(restored, event["tool_input"], "{self:?}: {reply}");
        assert!(
            command.contains(" hook-exec ") && command.ends_with(" -- cargo build"),
            "{self:?}: {command}"
        );
        command
    }
}

/// `/bin/sh -c <source>` as the vendor's hook runner and shell tool start
/// it: cleared environment, the fixture HOME and PATH, and the daemon's
/// socket the user's session resolves. Nothing names a vendor-specific
/// daemon.
pub fn shell(daemon: &Daemon, project: &Path, source: &str) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", source])
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", &daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
        .current_dir(project);
    instrumentation::forward(&mut shell);
    shell
}

/// Run to exit with `input` on standard input, under the 60 s watchdog.
pub fn output_with_input(command: &mut Command, input: &[u8], label: &str) -> Output {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = child_watchdog::Owned::spawn(command).unwrap();
    child.child.stdin.take().unwrap().write_all(input).unwrap();
    let status = child.wait(label).unwrap();
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    child
        .child
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut stdout)
        .unwrap();
    child
        .child
        .stderr
        .take()
        .unwrap()
        .read_to_end(&mut stderr)
        .unwrap();
    Output {
        status,
        stdout,
        stderr,
    }
}

/// A project root holding a `.git` directory.
pub fn project(root: &Path) -> PathBuf {
    let project = root.join("project");
    for directory in ["objects/info", "objects/pack", "refs/heads", "refs/tags"] {
        fs::create_dir_all(project.join(".git").join(directory)).unwrap();
    }
    fs::write(project.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(project.join(".git/config"), "").unwrap();
    project
}

/// An offline `cargo` on the fixture PATH that records each start.
pub fn cargo_stub(daemon: &Daemon) -> PathBuf {
    let marker = daemon.fixture.root.join("cargo-starts");
    let stub = daemon.fixture.root.join("bin/cargo");
    fs::write(
        &stub,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n",
            marker.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
    marker
}

pub fn starts(marker: &Path) -> usize {
    fs::read_to_string(marker).map_or(0, |text| text.lines().count())
}

/// The recent job records the daemon behind `socket` holds.
pub fn recent_jobs(socket: &Path) -> Vec<String> {
    let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
    for timeout in [
        stream.set_read_timeout(Some(std::time::Duration::from_secs(60))),
        stream.set_write_timeout(Some(std::time::Duration::from_secs(60))),
    ] {
        timeout.unwrap();
    }
    let mut request = arc_ipc::Request::new("vnd-006-status", OPERATION_JOB_STATUS);
    request.payload = json!(StatusRequest::Recent {});
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    assert!(response.error.is_none(), "{response:?}");
    match serde_json::from_value(response.result.unwrap()).unwrap() {
        StatusResult::Recent { jobs, .. } => jobs
            .into_iter()
            .map(|job| job.job_id.as_str().to_owned())
            .collect(),
        other => panic!("{other:?}"),
    }
}

/// Every Unix socket under `root`.
pub fn sockets(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_socket() {
                found.push(path);
            }
        }
    }
    found
}
