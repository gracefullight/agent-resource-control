//! Shared fixtures of the Lane A bypass cases: the offline `cargo` stub,
//! the vendor's shell, read-only row counts and the daemon's job records.
use super::Daemon;
use crate::instrumentation;
use arc_ipc::jobs::{StatusRequest, StatusResult, OPERATION_JOB_STATUS};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::Duration,
};

/// The offline `cargo` on the fixture PATH. Each start appends its argv to
/// `starts` and records its cwd and environment; it writes one line to each
/// stream and exits 7.
pub struct Stub {
    starts: PathBuf,
    cwd: PathBuf,
    env: PathBuf,
}

/// What one start of the original command did.
#[derive(Debug, PartialEq, Eq)]
pub struct Ran {
    pub argv: String,
    pub cwd: String,
    pub env: BTreeMap<String, String>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: Option<i32>,
}

impl Stub {
    pub fn install(daemon: &Daemon) -> Self {
        let root = &daemon.fixture.root;
        let stub = Self {
            starts: root.join("cargo-starts"),
            cwd: root.join("cargo-cwd"),
            env: root.join("cargo-env"),
        };
        let quote = |path: &Path| format!("'{}'", path.display());
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\npwd > {}\n/usr/bin/env > {}\nprintf 'stub-out\\n'\nprintf 'stub-err\\n' >&2\nexit 7\n",
            quote(&stub.starts),
            quote(&stub.cwd),
            quote(&stub.env)
        );
        let path = root.join("bin/cargo");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        stub
    }

    pub fn count(&self) -> usize {
        fs::read_to_string(&self.starts).map_or(0, |text| text.lines().count())
    }

    /// The last start's record, with the command's own streams and status.
    pub fn last(&self, output: Output) -> Ran {
        let argv = fs::read_to_string(&self.starts).unwrap();
        let mut env: BTreeMap<String, String> = fs::read_to_string(&self.env)
            .unwrap()
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        let mut expected = BTreeMap::new();
        instrumentation::include_expected(&mut expected);
        instrumentation::normalize_actual(&mut env, &expected);
        Ran {
            argv: argv.lines().last().unwrap().to_owned(),
            cwd: fs::read_to_string(&self.cwd).unwrap().trim_end().to_owned(),
            env,
            stdout: output.stdout,
            stderr: output.stderr,
            status: output.status.code(),
        }
    }
}

/// `/bin/sh -c <source>` as the vendor's shell tool starts a command: a
/// cleared environment with the fixture HOME, PATH and the user's daemon
/// socket, in the project directory.
pub fn vendor_shell(daemon: &Daemon, project: &Path, source: &str) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", source])
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", &daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
        .current_dir(project)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    instrumentation::forward(&mut shell);
    shell
}

/// The vendor runs a command: exactly one stub start, and what it did.
pub fn run_command(daemon: &Daemon, stub: &Stub, project: &Path, source: &str) -> Ran {
    let before = stub.count();
    let output = daemon.output(&mut vendor_shell(daemon, project, source), "vendor command");
    assert_eq!(stub.count(), before + 1, "{source}: {output:?}");
    stub.last(output)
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

/// Row counts of every ARC table, read-only. Host resource-pressure audit
/// rows are written on the Meter's own schedule, independent of any hook
/// event, so they are left out of the audit count.
pub fn counts(daemon: &Daemon) -> String {
    let sqlite = |sql: &str| {
        let mut command = Command::new("/usr/bin/sqlite3");
        command
            .env_clear()
            .env("HOME", &daemon.home)
            .args(["-readonly", daemon.fixture.database.to_str().unwrap(), sql])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let output = daemon.output(&mut command, "sqlite3 row counts");
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let tables = sqlite("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name<>'schema_migrations' ORDER BY name");
    let query = tables
        .lines()
        .map(|table| {
            let filter = if table == "audit_events" {
                " WHERE event_type<>'resource.pressure'"
            } else {
                ""
            };
            format!("SELECT '{table}',count(*) FROM \"{table}\"{filter}")
        })
        .collect::<Vec<_>>()
        .join(" UNION ALL ");
    assert!(
        query.contains("'jobs'") && query.contains("'audit_events'"),
        "{tables}"
    );
    sqlite(&query)
}

pub fn count_of(counts: &str, table: &str) -> usize {
    counts
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{table}|")))
        .unwrap_or_else(|| panic!("{table}: {counts}"))
        .parse()
        .unwrap()
}

pub fn audited(daemon: &Daemon, event_type: &str) -> usize {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .env("HOME", &daemon.home)
        .args([
            "-readonly",
            daemon.fixture.database.to_str().unwrap(),
            &format!("SELECT count(*) FROM audit_events WHERE event_type='{event_type}'"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = daemon.output(&mut command, "sqlite3 audit count");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

/// The daemon's recent job ids.
pub fn recent_jobs(socket: &Path) -> Vec<String> {
    let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
    for timeout in [
        stream.set_read_timeout(Some(Duration::from_secs(60))),
        stream.set_write_timeout(Some(Duration::from_secs(60))),
    ] {
        timeout.unwrap();
    }
    let mut request = arc_ipc::Request::new("lane-a-status", OPERATION_JOB_STATUS);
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

/// `run_hook` with the hook's socket redirected to `socket`.
pub fn hook_at(
    daemon: &Daemon,
    command: &str,
    event: &Value,
    input: &Path,
    socket: &Path,
) -> Output {
    fs::write(input, serde_json::to_vec(event).unwrap()).unwrap();
    let input = input.to_str().expect("UTF-8 fixture path");
    let script = format!("exec <'{}'\n{command}", input.replace('\'', "'\\''"));
    let process = daemon.arcctl(&daemon.home);
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", &script]).env_clear();
    for (name, value) in process.get_envs() {
        if let Some(value) = value {
            shell.env(name, value);
        }
    }
    shell
        .env(arc_core::ARC_SOCKET_PATH, socket)
        .current_dir(&daemon.home)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    daemon.output(&mut shell, "installed hook")
}
