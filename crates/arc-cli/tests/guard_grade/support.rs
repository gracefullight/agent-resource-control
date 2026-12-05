//! Fixtures of the Guard grade target: the installed Guard hook run as
//! Cursor's shell runs it, the offline `cargo` stub (with a holder mode
//! that keeps its Build permit until released), the offline Cursor
//! `agent` that the daemon's detection reads, the vendor's shell and
//! read-only SQLite reads. Every process gets a cleared environment, the
//! fixture HOME, an explicit PATH and explicit socket and database paths.
use crate::{child_watchdog, instrumentation, plugins_daemon::Daemon};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

const RECORDED: &str = include_str!(
    "../fixtures/agent_hooks/cursor/recorded/beforeShellExecution-cargo-build-rewrite.json"
);

/// The built `arcctl`, shell-quoted as the installer records it.
pub fn quoted_arcctl() -> String {
    format!("'{}'", env!("CARGO_BIN_EXE_arcctl").replace('\'', "'\\''"))
}

/// Built `arcctl` with `args` in the fixture HOME; must succeed.
pub fn arcctl(daemon: &Daemon, args: &[&str]) -> Output {
    let mut command = daemon.arcctl(&daemon.home);
    command.args(args);
    let output = daemon.output(&mut command, "arcctl");
    assert!(output.status.success(), "{args:?}: {output:?}");
    output
}

/// `arcctl hooks install cursor --grade guard --scope user`; the notice
/// and the recorded Guard command.
pub fn install_guard(daemon: &Daemon) -> (String, String) {
    let output = arcctl(
        daemon,
        &[
            "hooks", "install", "cursor", "--grade", "guard", "--scope", "user",
        ],
    );
    let notice = String::from_utf8(output.stderr).unwrap();
    let value = settings(daemon);
    let arc: Vec<&str> = value["hooks"]["beforeShellExecution"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["command"].as_str())
        .filter(|command| command.contains("ARC_CURSOR_HOOK_V1"))
        .collect();
    assert_eq!(arc.len(), 1, "{value}");
    let command = arc[0].to_owned();
    (notice, command)
}

pub fn settings(daemon: &Daemon) -> Value {
    serde_json::from_slice(&fs::read(daemon.home.join(".cursor/hooks.json")).unwrap()).unwrap()
}

/// The contract-derived beforeShellExecution event for `command` in `cwd`.
pub fn event(command: &str, cwd: &Path) -> Value {
    let mut event: Value = serde_json::from_str(RECORDED).unwrap();
    event["command"] = json!(command);
    event["cwd"] = json!(cwd);
    event["workspace_roots"] = json!([cwd]);
    event
}

/// Run the recorded hook `command` with `event` on stdin, as Cursor's
/// shell would, in the fixture's isolated environment plus `extra`.
pub fn run_hook(daemon: &Daemon, command: &str, event: &Value, extra: &[(&str, &str)]) -> Output {
    let input = daemon.fixture.root.join("guard-event.json");
    fs::write(&input, serde_json::to_vec(event).unwrap()).unwrap();
    let script = format!("exec <'{}'\n{command}", input.display());
    let template = daemon.arcctl(&daemon.home);
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", &script]).env_clear();
    for (name, value) in template.get_envs() {
        if let Some(value) = value {
            shell.env(name, value);
        }
    }
    for (name, value) in extra {
        shell.env(name, value);
    }
    shell.current_dir(&daemon.home);
    daemon.output(&mut shell, "installed Guard hook")
}

/// The Guard's response: exit 0 with one JSON object and no stderr.
pub fn response(output: &Output) -> Value {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("{e}: {output:?}"))
}

/// The offline Cursor `agent` on the daemon's PATH, at the recorded
/// version; its presence makes the daemon resolve Cursor in range.
pub fn cursor_agent(daemon: &Daemon, present: bool) {
    let path = daemon.fixture.root.join("bin/agent");
    if present {
        fs::write(&path, "#!/bin/sh\nprintf '2026.11.13-eacade1\\n'\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    } else {
        fs::remove_file(&path).unwrap();
    }
}

/// The offline `cargo`: each start appends its argv to `starts` and
/// records cwd and environment, writes one line to each stream and exits
/// 7. With `HOLD_UNTIL` set it is the permit holder instead: it records
/// only `HOLD_READY` and waits for the `HOLD_UNTIL` file.
pub struct Stub {
    dir: PathBuf,
}

/// What one start of the managed command did.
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
        let dir = daemon.fixture.root.join("stub");
        fs::create_dir_all(&dir).unwrap();
        let q = |name: &str| format!("'{}'", dir.join(name).display());
        let script = format!(
            "#!/bin/sh\nif [ -n \"$HOLD_UNTIL\" ]; then : > \"$HOLD_READY\"; while [ ! -e \"$HOLD_UNTIL\" ]; do /bin/sleep 0.05; done; exit 0; fi\nprintf '%s\\n' \"$*\" >> {}\npwd > {}\n/usr/bin/env > {}\nprintf 'stub-out\\n'\nprintf 'stub-err\\n' >&2\nexit 7\n",
            q("starts"),
            q("cwd"),
            q("env")
        );
        let path = daemon.fixture.root.join("bin/cargo");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir }
    }

    pub fn count(&self) -> usize {
        fs::read_to_string(self.dir.join("starts")).map_or(0, |text| text.lines().count())
    }

    /// The last start's record with the command's own streams and status.
    pub fn last(&self, stdout: Vec<u8>, stderr: Vec<u8>, status: Option<i32>) -> Ran {
        let read = |name: &str| fs::read_to_string(self.dir.join(name)).unwrap();
        let mut env: BTreeMap<String, String> = read("env")
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let mut expected = BTreeMap::new();
        instrumentation::include_expected(&mut expected);
        instrumentation::normalize_actual(&mut env, &expected);
        Ran {
            argv: read("starts").lines().last().unwrap().to_owned(),
            cwd: read("cwd").trim_end().to_owned(),
            env,
            stdout,
            stderr,
            status,
        }
    }
}

/// `/bin/sh -c <source>` as Cursor's shell tool starts a command: a
/// cleared environment with the fixture HOME, PATH and socket, in `cwd`.
pub fn vendor_shell(daemon: &Daemon, cwd: &Path, source: &str) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", source])
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", &daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
        .current_dir(cwd)
        .stdin(Stdio::null());
    instrumentation::forward(&mut shell);
    shell
}

/// One read-only SQLite query of the fixture database.
pub fn sqlite(daemon: &Daemon, sql: &str) -> String {
    let mut command = Command::new("/usr/bin/sqlite3");
    command.env_clear().env("HOME", &daemon.home).args([
        "-readonly",
        daemon.fixture.database.to_str().unwrap(),
        sql,
    ]);
    let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// Poll an observed condition with a 60 s diagnostic watchdog.
pub fn eventually(label: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "watchdog: {label}");
        std::thread::sleep(Duration::from_millis(20));
    }
}
