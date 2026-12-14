//! Lane C fixtures: a real resident daemon (`SweepDaemon`), the built
//! `arcctl launch`, an offline fixture agent (`/bin/sh`) that starts a
//! CPU-burning child, read and write access to the fixture database through
//! `/usr/bin/sqlite3`, and the sweep clock seam (`ARC_SWEEP_CLOCK_SHIFT_FILE`).
//!
//! Every process gets a cleared environment, the fixture's temporary HOME,
//! an explicit PATH and LLVM_PROFILE_FILE through the shared helper. The
//! launcher runs in its own session (no controlling terminal), so the agent
//! leads its own process group exactly as in a headless run. Every launcher,
//! agent and burner is killed on drop on every exit path, only while its
//! recorded identity still names the same process. Waits observe state with
//! a 60 s diagnostic watchdog; ages come from the clock seam, never sleeps.
use crate::{child_watchdog, instrumentation, sweep_daemon::SweepDaemon};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use serde_json::Value;
use std::{
    fs, io,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

/// SRS 12.2 grace (10 minutes) plus one minute.
pub const PAST_GRACE_MS: i64 = 660_000;
/// The SIGTERM grace (5 s) plus one second.
pub const PAST_TERM_GRACE_MS: i64 = 6_000;

/// The CPU-burning child: logs each SIGTERM; `graceful` then exits.
pub const BURNER: &str = r#"( trap 'echo TERM >> "$D/burner.log"; [ "$MODE" = graceful ] && exit 0' TERM
  while :; do :; done ) &
echo $! > "$D/burner.tmp"; mv "$D/burner.tmp" "$D/burner.pid"
exit 0"#;

/// The shell of an agent whose Reaper registration a test waits for. On
/// macOS the /bin/sh shim re-execs bash under the same PID; the wrapper may
/// capture the child before or after that exec, and the daemon refuses a
/// registration whose executable has changed since, so the agent would stay
/// unregistered. bash itself never changes its executable.
pub const AGENT_SHELL: &str = if cfg!(target_os = "macos") {
    "/bin/bash"
} else {
    "/bin/sh"
};

pub fn until<T>(label: &str, mut observe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + child_watchdog::WATCHDOG;
    loop {
        if let Some(value) = observe() {
            return value;
        }
        assert!(Instant::now() < deadline, "{label}: 60 s watchdog expired");
        thread::sleep(Duration::from_millis(10));
    }
}

/// [`until`], naming the last observed state when the watchdog expires.
pub fn until_or<T>(
    label: &str,
    mut observe: impl FnMut() -> Option<T>,
    diagnose: impl Fn() -> String,
) -> T {
    let deadline = Instant::now() + child_watchdog::WATCHDOG;
    loop {
        if let Some(value) = observe() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "{label}: 60 s watchdog expired; observed: {}",
            diagnose()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

/// A process this test started or observed, killed (with its group) on drop
/// while its recorded identity still names it.
pub struct Held {
    pub identity: ProcessIdentity,
    group: i32,
}

impl Held {
    pub fn new(pid: u32) -> Self {
        let identity = ProcessIdentity::capture(pid).unwrap();
        // SAFETY: getpgid has no memory preconditions.
        let group = unsafe { libc::getpgid(pid as i32) };
        Self { identity, group }
    }
    pub fn alive(&self) -> bool {
        probe_live(&self.identity) == IdentityStatus::VerifiedMatch
    }
    pub fn gone(&self) -> bool {
        matches!(
            probe_live(&self.identity),
            IdentityStatus::Missing | IdentityStatus::Mismatch
        )
    }
    pub fn pid(&self) -> u32 {
        self.identity.pid
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if self.alive() {
            // SAFETY: kill has no memory preconditions; the identity was
            // verified immediately before.
            unsafe {
                if self.group > 1 {
                    libc::kill(-self.group, libc::SIGKILL);
                }
                libc::kill(self.identity.pid as i32, libc::SIGKILL);
            }
        }
    }
}

/// `arcctl launch` as the leader of its own session; its session and
/// group are killed on drop.
pub struct Launcher {
    child: Child,
    reaped: bool,
}

impl Launcher {
    fn spawn(command: &mut Command) -> Self {
        // SAFETY: setsid is async-signal-safe and touches only this child.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Self {
            child: command.spawn().unwrap(),
            reaped: false,
        }
    }
    /// The launcher's exit, once it has exited (reaped here).
    pub fn exited(&mut self) -> Option<ExitStatus> {
        let status = self.child.try_wait().ok().flatten();
        self.reaped |= status.is_some();
        status
    }
    pub fn wait(&mut self) -> ExitStatus {
        let status = child_watchdog::wait_child(&mut self.child, "arcctl launch").unwrap();
        self.reaped = true;
        status
    }
}

impl Drop for Launcher {
    fn drop(&mut self) {
        if !self.reaped {
            // SAFETY: the group was created for this child by setsid.
            unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) };
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub struct Lab {
    pub daemon: SweepDaemon,
    pub clock: PathBuf,
    /// The cadence's tick log, when the fast test cadence is configured.
    pub ticks: PathBuf,
}

impl Lab {
    pub fn start() -> Self {
        Self::start_with(false)
    }

    /// With `cadence`, the sweep cadence ticks every 50 ms and logs each
    /// tick (`ARC_RETENTION_INTERVAL_MS`, `ARC_SWEEP_TICK_FILE`).
    pub fn start_with(cadence: bool) -> Self {
        let mut daemon = SweepDaemon::prepare();
        let clock = daemon.fixture.root.join("clock-shift");
        let ticks = daemon.fixture.root.join("ticks");
        fs::write(&clock, "0").unwrap();
        daemon = daemon.with_env("ARC_SWEEP_CLOCK_SHIFT_FILE", &clock);
        if cadence {
            daemon = daemon
                .with_env("ARC_RETENTION_INTERVAL_MS", "50")
                .with_env("ARC_SWEEP_TICK_FILE", &ticks);
        }
        Self {
            daemon: daemon.start(),
            clock,
            ticks,
        }
    }

    /// Move the sweep clock to `ms` after the real clock.
    pub fn shift(&self, ms: i64) {
        let pending = self.clock.with_extension("tmp");
        fs::write(&pending, ms.to_string()).unwrap();
        fs::rename(pending, &self.clock).unwrap();
    }

    pub fn dir(&self, tag: &str) -> PathBuf {
        let dir = self.daemon.fixture.root.join(tag);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `arcctl launch claude -- <program> <args>` in its own session.
    pub fn launch(&self, dir: &Path, mode: &str, program: &Path, args: &[&str]) -> Launcher {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &self.daemon.home)
            .env("PATH", &self.daemon.path)
            .env(arc_core::ARC_SOCKET_PATH, &self.daemon.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &self.daemon.fixture.database)
            .env("D", dir)
            .env("MODE", mode)
            .current_dir(&self.daemon.home)
            .args(["launch", "claude", "--"])
            .arg(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(fs::File::create(dir.join("launch.out")).unwrap())
            .stderr(fs::File::create(dir.join("launch.err")).unwrap());
        instrumentation::forward(&mut command);
        Launcher::spawn(&mut command)
    }

    /// A launch whose agent starts the burner and exits: the burner outlives
    /// the closed session. Returns it once its birth and the session's close
    /// are recorded.
    pub fn orphan(&self, tag: &str, mode: &str) -> Orphan {
        let dir = self.dir(tag);
        let mut launcher = self.launch(&dir, mode, Path::new("/bin/sh"), &["-c", BURNER]);
        let pid = until("burner pid", || read_pid(&dir.join("burner.pid")));
        let burner = Held::new(pid);
        assert!(
            launcher.wait().success(),
            "{}",
            read(&dir.join("launch.err"))
        );
        let resource = until("launch birth recorded", || {
            Some(self.sql(&format!(
                "SELECT resource_id FROM resource_births WHERE sweep_kind='process' AND pid={pid}"
            )))
            .filter(|id| !id.is_empty())
        });
        until("launch session closed", || {
            (self.sql(&format!(
                "SELECT count(*) FROM audit_events WHERE event_type='session.closed' AND entity_id=
                 (SELECT session_key FROM resource_births WHERE pid={pid})"
            )) == "1")
                .then_some(())
        });
        Orphan {
            dir,
            burner,
            resource,
        }
    }

    /// AT-SWP-02's agent: a copy of `arcctl` named `claude-cli`, launched
    /// as `arcctl launch claude -- claude-cli exec -- <shell> -c ...`, whose
    /// managed child burns CPU while the launch session stays open. Returns
    /// once both PIDs are known; [`OlderAgent::upgrade`] then installs a
    /// newer version over the running agent's executable.
    pub fn older_agent(&self, tag: &str) -> OlderAgent {
        let dir = self.dir(tag);
        let program = dir.join("claude-cli");
        fs::copy(env!("CARGO_BIN_EXE_arcctl"), &program).unwrap();
        let inner = r#"echo $PPID > "$D/agent.tmp"; mv "$D/agent.tmp" "$D/agent.pid"
echo $$ > "$D/burner.tmp"; mv "$D/burner.tmp" "$D/burner.pid"
trap 'echo TERM >> "$D/burner.log"' TERM
while :; do :; done"#;
        let launcher = self.launch(
            &dir,
            "graceful",
            &program,
            &["exec", "--", AGENT_SHELL, "-c", inner],
        );
        let err = || read(&dir.join("launch.err"));
        let burner = Held::new(until_or(
            "burner",
            || read_pid(&dir.join("burner.pid")),
            err,
        ));
        let agent = Held::new(until_or("agent", || read_pid(&dir.join("agent.pid")), err));
        OlderAgent {
            _launcher: launcher,
            agent,
            burner,
            program,
            dir,
        }
    }

    pub fn arcctl(&self, args: &[&str]) -> Output {
        self.daemon.arcctl(args)
    }

    /// `arcctl sweep run --now --kind process --json`, its result object.
    pub fn run(&self) -> Value {
        let output = self.arcctl(&["sweep", "run", "--now", "--kind", "process", "--json"]);
        assert!(output.status.success(), "{output:?}");
        let line: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(line["kind"], "process", "{line}");
        line["result"].clone()
    }

    fn sqlite(&self, readonly: bool, statement: &str) -> String {
        let mut command = Command::new("/usr/bin/sqlite3");
        command.env_clear();
        if readonly {
            command.arg("-readonly");
        }
        command
            .args(["-cmd", ".timeout 10000"])
            .arg(&self.daemon.fixture.database)
            .arg(statement);
        let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
        assert!(output.status.success(), "{statement}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    /// One read-only query; rows joined by newlines, columns by `|`.
    pub fn sql(&self, query: &str) -> String {
        self.sqlite(true, query)
    }

    /// One fixture write (a test-side record change), outside the daemon.
    pub fn write(&self, statement: &str) {
        self.sqlite(false, statement);
    }

    /// The process ledger row of a resource: `state|protection_reason`.
    pub fn ledger(&self, resource: &str) -> String {
        self.sql(&format!(
            "SELECT g.state||'|'||coalesce(g.protection_reason,'') FROM gc_operations g
             WHERE g.resource_id='{resource}' AND g.ledger_kind_ext='process'"
        ))
    }

    /// The signals recorded for a resource's ledger row, oldest first.
    pub fn signals(&self, resource: &str) -> Vec<String> {
        let rows = self.sql(&format!(
            "SELECT json_extract(a.payload_redacted_json,'$.signal') FROM audit_events a
             JOIN gc_operations g ON g.id=a.entity_id WHERE a.event_type='sweep.process.signal'
             AND g.resource_id='{resource}' ORDER BY a.rowid"
        ));
        rows.lines().map(str::to_owned).collect()
    }
}

pub struct Orphan {
    pub dir: PathBuf,
    pub burner: Held,
    pub resource: String,
}

impl Orphan {
    /// Each SIGTERM the burner handled, as logged by the burner itself.
    pub fn log(&self) -> String {
        read(&self.dir.join("burner.log"))
    }
}

/// An agent on an open launch session and its CPU-burning child.
pub struct OlderAgent {
    _launcher: Launcher,
    pub agent: Held,
    pub burner: Held,
    pub program: PathBuf,
    pub dir: PathBuf,
}

impl OlderAgent {
    /// A newer version is installed over the running agent's executable.
    pub fn upgrade(&self) {
        fs::File::open(&self.program)
            .unwrap()
            .set_modified(std::time::SystemTime::now() + Duration::from_secs(3600))
            .unwrap();
    }

    /// Every SIGTERM the burner handled, as logged by the burner itself.
    pub fn log(&self) -> String {
        read(&self.dir.join("burner.log"))
    }
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

pub fn read_pid(path: &Path) -> Option<u32> {
    read(path).trim().parse().ok()
}

/// Wait until the sweep cadence has ticked `count` more times.
pub fn ticks(file: &Path, count: usize) {
    let start = read(file).lines().count();
    until("sweep cadence ticks", || {
        (read(file).lines().count() >= start + count).then_some(())
    });
}

/// Wait until `held` has ended (the daemon's own confirmation came first).
pub fn ended(held: &Held) {
    until("process ended", || held.gone().then_some(()));
}

pub fn stdout(output: &Output) -> String {
    SweepDaemon::stdout(output)
}

/// A process started outside ARC with the same executable and script; it
/// is killed and reaped on drop.
pub struct Unowned {
    child: Child,
    pub held: Held,
}

impl Unowned {
    pub fn start(dir: &Path) -> Self {
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("D", dir)
            .args([
                "-c",
                r#"trap 'echo TERM >> "$D/burner.log"; exit 0' TERM
echo $$ > "$D/burner.tmp"; mv "$D/burner.tmp" "$D/burner.pid"
while :; do :; done"#,
            ])
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        instrumentation::forward(&mut command);
        let child = command.spawn().unwrap();
        let pid = until("unowned pid", || read_pid(&dir.join("burner.pid")));
        assert_eq!(pid, child.id());
        Self {
            held: Held::new(pid),
            child,
        }
    }
}

impl Drop for Unowned {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `policy.changed` audit rows of `sweeper.processes`, read-only through sqlite3.
pub fn changes(database: &Path) -> Vec<Value> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-readonly", "-json", "-cmd", ".timeout 10000"])
        .arg(database)
        .arg(
            "SELECT json_extract(payload_redacted_json,'$.before.enabled') AS before,
                json_extract(payload_redacted_json,'$.after.enabled') AS after
             FROM audit_events WHERE event_type='policy.changed' AND entity_id='sweeper.processes'
             ORDER BY rowid",
        );
    let output = child_watchdog::output(&mut command, "sqlite3 read").unwrap();
    assert!(output.status.success(), "{output:?}");
    if output.stdout.is_empty() {
        Vec::new()
    } else {
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

/// The `gc.*` audit classes written for one ledger row, oldest first, each
/// with its masked identity and audit id.
pub fn gc_audit(lab: &Lab, resource: &str) -> Vec<String> {
    lab.sql(&format!(
        "SELECT a.event_type||'|'||json_extract(a.payload_redacted_json,'$.masked_path')||'|'||
         length(a.id) FROM audit_events a JOIN gc_operations g ON g.id=a.entity_id
         WHERE g.resource_id='{resource}' AND a.event_type LIKE 'gc.%' ORDER BY a.rowid"
    ))
    .lines()
    .map(str::to_owned)
    .collect()
}

/// Wait (on observed state, with a 60 s watchdog) until the birth made by
/// starting the orphan's resource has released its lease: the exit record
/// ends it once the command that created the resource is gone. A pass that
/// runs earlier only reads the resource as owned by an active lease, so it
/// judges nothing yet.
pub fn settled_owner_lease(lab: &Lab, orphan: &Orphan) {
    until("owner lease settled", || {
        let state = lab.sql(&format!(
            "SELECT state FROM resource_leases WHERE resource_id='{}'",
            orphan.resource
        ));
        (state == "ENDED").then_some(())
    });
}
