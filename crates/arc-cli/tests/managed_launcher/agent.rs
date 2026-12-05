//! The offline fixture agent and its CPU-burning child, the offline `cargo`
//! stub, the launcher run and the read-only SQLite reads of the Managed
//! Launcher target. Every process gets a cleared environment, the
//! fixture's temporary HOME, an explicit PATH and explicit socket and
//! database paths; agent and burner are killed on drop on every exit path.
use crate::{child_watchdog, instrumentation, plugins_daemon::Daemon};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

/// The agent records its argv, cwd, environment and stdin line, writes one
/// line to each stream, starts a burner that spins until `release` exists
/// and publishes both pids. After the burner ends it runs the inner
/// managed build, records its status and exits 3. With `baseline` present
/// it only records argv, cwd and environment and exits 0, so a direct run
/// gives the expected values for an identical environment.
const AGENT: &str = r#"#!/bin/sh
d="$AGENT_DIR"
if [ -e "$d/baseline" ]; then
  /usr/bin/env > "$d/env.baseline"; pwd > "$d/cwd.baseline"
  for a in "$@"; do printf '[%s]\n' "$a"; done > "$d/argv.baseline"
  exit 0
fi
/usr/bin/env > "$d/env"; pwd > "$d/cwd"
for a in "$@"; do printf '[%s]\n' "$a"; done > "$d/argv"
printf 'start\n' >> "$d/starts"
IFS= read -r line; printf '%s\n' "$line" > "$d/stdin"
printf 'agent-out\n'; printf 'agent-err\n' >&2
if [ -e "$d/sleep" ]; then
  printf '%s\n' "$$" > "$d/agent.pid"
  exec /bin/sleep 600
fi
( while [ ! -e "$d/release" ]; do :; done ) &
printf '%s\n' "$!" > "$d/burner.tmp"; mv "$d/burner.tmp" "$d/burner.pid"
printf '%s\n' "$$" > "$d/agent.tmp"; mv "$d/agent.tmp" "$d/agent.pid"
wait
"$ARCCTL" exec -- cargo build > "$d/inner.out" 2> "$d/inner.err"
printf '%s\n' "$?" > "$d/inner.status"
exit 3
"#;

/// The agent's argv after its program name: quoting-sensitive words.
pub const ARGV: [&str; 4] = ["--print", "two words", "", "|"];

pub struct Agent {
    pub dir: PathBuf,
    pub bin: PathBuf,
}

impl Agent {
    /// `cursor-agent` and a `cargo` stub in their own PATH directory.
    pub fn install(daemon: &Daemon) -> Self {
        let dir = daemon.fixture.root.join("agent");
        let bin = daemon.fixture.root.join("agent-bin");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let cargo = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 7\n",
            dir.join("cargo-starts").display()
        );
        for (name, script) in [("cursor-agent", AGENT), ("cargo", cargo.as_str())] {
            let path = bin.join(name);
            fs::write(&path, script).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { dir, bin }
    }

    /// The explicit PATH: the agent directory, then the daemon fixture's.
    pub fn path(&self, daemon: &Daemon) -> OsString {
        let mut path = self.bin.clone().into_os_string();
        path.push(":");
        path.push(&daemon.path);
        path
    }

    /// The isolated environment of both the launcher and the baseline.
    pub fn environment(&self, daemon: &Daemon, command: &mut Command) {
        command
            .env_clear()
            .env("HOME", &daemon.home)
            .env("PATH", self.path(daemon))
            .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &daemon.fixture.database)
            .env("AGENT_DIR", &self.dir)
            .env("ARCCTL", env!("CARGO_BIN_EXE_arcctl"))
            .env("EXTRA", "kept 'as' is");
        instrumentation::forward(command);
    }

    /// `arcctl launch <vendor> -- cursor-agent ARGV...` in `cwd`, with the
    /// stdin line `agent-in` and its streams captured to files.
    pub fn launch(&self, daemon: &Daemon, vendor: &str, cwd: &Path) -> child_watchdog::Owned {
        let stdin = self.dir.join("launch.stdin");
        fs::write(&stdin, "agent-in\n").unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .args(["launch", vendor, "--", "cursor-agent"])
            .args(ARGV);
        self.environment(daemon, &mut command);
        command
            .current_dir(cwd)
            .stdin(fs::File::open(stdin).unwrap())
            .stdout(fs::File::create(self.dir.join("launch.out")).unwrap())
            .stderr(fs::File::create(self.dir.join("launch.err")).unwrap());
        child_watchdog::Owned::spawn(&mut command).unwrap()
    }

    /// The agent run directly, without ARC, in the same environment and cwd.
    pub fn baseline(&self, daemon: &Daemon, cwd: &Path) {
        fs::write(self.dir.join("baseline"), "").unwrap();
        let mut command = Command::new(self.bin.join("cursor-agent"));
        command.args(ARGV);
        self.environment(daemon, &mut command);
        command.current_dir(cwd);
        let status = child_watchdog::output(&mut command, "baseline agent").unwrap();
        assert!(status.status.success(), "{status:?}");
        fs::remove_file(self.dir.join("baseline")).unwrap();
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.dir.join(name)).unwrap_or_default()
    }

    pub fn env(&self, name: &str) -> BTreeMap<String, String> {
        let mut env: BTreeMap<String, String> = self
            .read(name)
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let mut expected = BTreeMap::new();
        instrumentation::include_expected(&mut expected);
        instrumentation::normalize_actual(&mut env, &expected);
        env
    }

    /// Wait (observed state, 60 s watchdog) for a published pid file.
    pub fn pid(&self, name: &str) -> i32 {
        eventually(&format!("{name} published"), || {
            self.read(name).trim().parse::<i32>().ok()
        })
    }
}

impl Drop for Agent {
    /// Release the burner and kill any fixture process still running.
    fn drop(&mut self) {
        let _ = fs::write(self.dir.join("release"), "");
        for name in ["burner.pid", "agent.pid"] {
            if let Ok(pid) = self.read(name).trim().parse::<i32>() {
                // SAFETY: kill has no memory preconditions; the pid is the
                // fixture's own published child.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        }
    }
}

/// Poll an observed condition with a 60 s diagnostic watchdog.
pub fn eventually<T>(label: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(value) = probe() {
            return value;
        }
        assert!(Instant::now() < deadline, "watchdog: {label}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// One read-only SQLite query of the fixture database.
pub fn sqlite(daemon: &Daemon, sql: &str) -> String {
    sqlite_file(daemon, &daemon.fixture.database, sql)
}

/// The daemon's attribution interval store beside its database.
pub fn intervals(daemon: &Daemon) -> PathBuf {
    let database = fs::canonicalize(&daemon.fixture.database).unwrap();
    let name = database.file_name().unwrap().to_str().unwrap();
    database
        .with_file_name(format!(".{name}.attribution"))
        .join("intervals.sqlite3")
}

/// One read-only SQLite query of a fixture database file.
pub fn sqlite_file(daemon: &Daemon, file: &Path, sql: &str) -> String {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .env("HOME", &daemon.home)
        .args(["-readonly", file.to_str().unwrap(), sql])
        .stdin(Stdio::null());
    let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// The exit status of a launcher, waited with the shared watchdog.
pub fn finish(mut launcher: child_watchdog::Owned) -> ExitStatus {
    launcher.wait("arcctl launch").unwrap()
}
