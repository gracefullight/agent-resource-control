//! The Lane A fixture: a real resident daemon, the Claude Code hook
//! installed by built `arcctl hooks install claude --scope user` into a
//! temporary HOME, and fixture transcripts. A recorded Claude Code
//! PreToolUse payload (re-addressed to the fixture session and transcript)
//! goes through the installed hook; the command it returns is executed by a
//! fixture "agent" (`/bin/sh`) through the vendor's shell tool (a nested
//! `/bin/sh`), so `hook-exec` reports the record birth exactly as on the
//! user's path. The managed `cargo` is an offline stub on the fixture PATH.
//! No live vendor session, real account configuration, real transcript or
//! non-loopback address is used. Every wait observes state under a 60 s
//! watchdog; every background child is owned and stopped on drop.
#![allow(dead_code)] // Each test uses the subset it needs.
use crate::{child_watchdog, instrumentation, native, sweep_daemon::SweepDaemon};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

pub const CLOCK_SHIFT: &str = "ARC_SWEEP_CLOCK_SHIFT_FILE";
/// Past the 14-day internal TTL.
pub const EXPIRED_MS: u64 = 15 * 24 * 60 * 60 * 1000;
/// Planted content that must never leave the record file.
pub const CONVERSATION_MARKER: &str = "ARC-PLANTED-CONVERSATION-7f3a";
pub const COOKIE_MARKER: &str = "ARC-PLANTED-COOKIE-91c2";
pub const TOKEN_MARKER: &str = "sk-ARC-PLANTED-TOKEN-4be8";
pub const MARKERS: [&str; 3] = [CONVERSATION_MARKER, COOKIE_MARKER, TOKEN_MARKER];

pub struct Lab {
    pub daemon: SweepDaemon,
    /// Canonical fixture HOME.
    pub home: PathBuf,
    pub project: PathBuf,
    /// The installed hook command from `~/.claude/settings.json`.
    pub installed: String,
    clock: PathBuf,
    /// `device:inode` of every fixture transcript, kept past its deletion.
    ids: RefCell<HashMap<PathBuf, (u64, u64)>>,
}

/// A Claude Code 2.x transcript carrying the planted markers.
pub fn claude_transcript(session: &str) -> String {
    let lines = [
        json!({"type":"user","version":"2.1.327","sessionId":session,
            "message":{"role":"user","content":format!("please build {CONVERSATION_MARKER}")}}),
        json!({"type":"assistant","version":"2.1.327","sessionId":session,
            "message":{"role":"assistant","content":format!(
                "Cookie: session={COOKIE_MARKER}; Authorization: Bearer {TOKEN_MARKER}")}}),
        json!({"type":"user","version":"2.1.327","sessionId":session,
            "message":{"role":"user","content":"x".repeat(6000)}}),
    ];
    lines.iter().map(|l| format!("{l}\n")).collect()
}

impl Lab {
    pub fn start() -> Self {
        Self::with(SweepDaemon::prepare())
    }

    pub fn with(prepared: SweepDaemon) -> Self {
        let clock = prepared.fixture.root.join("clock-shift");
        fs::write(&clock, "0").unwrap();
        prepared.stub("cargo", "#!/bin/sh\nexit 0\n");
        let daemon = prepared.with_env(CLOCK_SHIFT, &clock).start();
        let home = fs::canonicalize(&daemon.home).unwrap();
        let project = home.join("work/project");
        for directory in ["objects/info", "objects/pack", "refs/heads", "refs/tags"] {
            fs::create_dir_all(project.join(".git").join(directory)).unwrap();
        }
        fs::write(project.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(project.join(".git/config"), "").unwrap();
        let mut lab = Self {
            daemon,
            home,
            project,
            installed: String::new(),
            clock,
            ids: RefCell::default(),
        };
        lab.installed = lab.install();
        lab
    }

    /// A command with the fixture's isolated environment, in the project.
    pub fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let d = &self.daemon;
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", &d.path)
            .env(arc_core::ARC_SOCKET_PATH, &d.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &d.fixture.database)
            .current_dir(&self.project);
        instrumentation::forward(&mut command);
        command
    }

    fn install(&self) -> String {
        let mut command = self.command(env!("CARGO_BIN_EXE_arcctl"));
        command.args(["hooks", "install", "claude", "--scope", "user"]);
        let output = child_watchdog::output(&mut command, "install the Claude hook").unwrap();
        assert!(output.status.success(), "{output:?}");
        let settings: Value =
            serde_json::from_slice(&fs::read(self.home.join(".claude/settings.json")).unwrap())
                .unwrap();
        let entry = &settings["hooks"]["PreToolUse"][0];
        assert_eq!(entry["matcher"], "Bash", "{settings}");
        entry["hooks"][0]["command"].as_str().unwrap().to_owned()
    }

    /// Write a fixture transcript `~/.claude/projects/-work-project/<session>.jsonl`.
    pub fn transcript(&self, session: &str, contents: &[u8]) -> PathBuf {
        let dir = self.home.join(".claude/projects/-work-project");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{session}.jsonl"));
        fs::write(&path, contents).unwrap();
        let m = fs::metadata(&path).unwrap();
        self.ids
            .borrow_mut()
            .insert(path.clone(), (m.dev(), m.ino()));
        path
    }

    fn id(&self, path: &Path) -> (u64, u64) {
        if let Some(id) = self.ids.borrow().get(path) {
            return *id;
        }
        let m = fs::metadata(path).unwrap();
        (m.dev(), m.ino())
    }

    /// The identity path (`/.vol/<device>/<inode>`) the hook forwards and
    /// `resource_objects` keeps for a record: never its name.
    pub fn identity(&self, path: &Path) -> String {
        let (device, inode) = self.id(path);
        format!("/.vol/{device}/{inode}")
    }

    /// The end of a record's display path: its inode, never its name.
    pub fn shown(&self, path: &Path) -> String {
        format!("/… (inode {})", self.id(path).1)
    }

    /// The recorded Claude Code 2.1.327 PreToolUse event for `cargo build`,
    /// re-addressed to this session, transcript and project.
    pub fn event(&self, session: &str, transcript: &Path) -> Value {
        let mut event: Value = serde_json::from_str(include_str!(
            "../fixtures/agent_hooks/claude-recorded-2.1.327-cargo-build.json"
        ))
        .unwrap();
        event["session_id"] = json!(session);
        event["transcript_path"] = json!(transcript);
        event["cwd"] = json!(self.project);
        event
    }

    /// Pass the event through the installed hook; the returned command must
    /// carry the hook-observed record's identity path before its separator
    /// and never the raw session id (AT-TRF-09, VND-009), which Claude Code
    /// also uses as the transcript's file name.
    pub fn hook(&self, session: &str, transcript: &Path) -> String {
        let mut shell = self.command("/bin/sh");
        shell
            .args(["-c", &self.installed])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let event = serde_json::to_vec(&self.event(session, transcript)).unwrap();
        let output = with_input(&mut shell, &event, "installed Claude hook");
        assert!(output.status.success(), "{output:?}");
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        let command = response["hookSpecificOutput"]["updatedInput"]["command"]
            .as_str()
            .unwrap_or_else(|| panic!("no rewrite: {response}"))
            .to_owned();
        let quoted = format!(
            " --arc-record '{}' -- cargo build",
            self.identity(transcript)
        );
        assert!(command.ends_with(&quoted), "{command}");
        assert!(command.contains(" --arc-session "), "{command}");
        // The session travels only as its 64-hex digest, and the record only
        // by identity: neither the raw id nor the transcript's name leaves.
        assert!(
            !command.contains(session) && !command.contains(".jsonl"),
            "the raw session id left the hook: {command}"
        );
        command
    }

    /// The agent's shell-tool invocation of a returned command. The trailing
    /// statements keep each shell from exec'ing into its last command, so
    /// `hook-exec`'s parent is the tool shell and its grandparent the agent.
    fn agent(&self, returned: &str, script: &str) -> Command {
        let mut agent = self.command("/bin/sh");
        agent.args(["-c", script, &format!("{returned}; s=$?; exit $s")]);
        agent
    }

    /// One agent turn whose agent process ends with it.
    pub fn turn(&self, session: &str, transcript: &Path) {
        let returned = self.hook(session, transcript);
        let mut agent = self.agent(&returned, r#"/bin/sh -c "$0"; s=$?; exit $s"#);
        let output: Output = child_watchdog::output(&mut agent, "agent turn").unwrap();
        assert!(output.status.success(), "{output:?}");
        self.wait_birth(transcript);
    }

    /// One agent turn whose agent process stays alive (prints `ready`)
    /// until its standard input closes.
    pub fn live_turn(&self, session: &str, transcript: &Path) -> native::OwnedChild {
        let returned = self.hook(session, transcript);
        let script = r#"/bin/sh -c "$0" >/dev/null 2>&1 || exit 1; echo ready; read _; exit 0"#;
        let mut agent = self.agent(&returned, script);
        agent
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = native::OwnedChild::new(agent.spawn().unwrap());
        ready(&mut child);
        self.wait_birth(transcript);
        child
    }

    fn wait_birth(&self, transcript: &Path) {
        let rows = self.query(&format!(
            "SELECT b.source,b.ownership_level,b.session_key FROM resource_births_gc b
             JOIN resource_objects r ON r.id=b.resource_id
             WHERE b.sweep_kind='conversation' AND r.canonical_path='{}'",
            self.identity(transcript)
        ));
        assert!(!rows.is_empty(), "no conversation birth recorded");
        assert_eq!(rows[0]["source"], "hook_exec", "{rows:?}");
        assert_eq!(rows[0]["ownership_level"], "PROVEN", "{rows:?}");
        assert_eq!(rows[0]["session_key"].as_str().unwrap().len(), 64);
    }

    /// Move the sweep clock past the TTL (no waiting).
    pub fn expire(&self) {
        fs::write(&self.clock, EXPIRED_MS.to_string()).unwrap();
    }

    pub fn ok(&self, args: &[&str]) -> String {
        let output = self.daemon.arcctl(args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        SweepDaemon::stdout(&output)
    }

    /// `sweep run --now --kind conversation --json`: the pass result.
    pub fn run(&self) -> Value {
        let line = self.ok(&["sweep", "run", "--now", "--kind", "conversation", "--json"]);
        let value: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(value["kind"], "conversation", "{value}");
        value["result"].clone()
    }

    pub fn switch(&self, key: &str, on: bool) {
        self.ok(&["switch", "set", key, if on { "on" } else { "off" }]);
    }

    /// `gc.conversation.removed` from `sweep metrics` (zero-omitted).
    pub fn removed(&self) -> u64 {
        let metrics = self.daemon.json(&["sweep", "metrics"]);
        metrics["gc.conversation.removed"].as_u64().unwrap_or(0)
    }

    /// `gc.skipped.protected` from `sweep metrics` (MET-030, zero-omitted).
    pub fn skipped_protected(&self) -> u64 {
        let metrics = self.daemon.json(&["sweep", "metrics"]);
        metrics["gc.skipped.protected"].as_u64().unwrap_or(0)
    }

    /// `sweep inventory --kind conversation` as text.
    pub fn inventory(&self) -> String {
        self.ok(&["sweep", "inventory", "--kind", "conversation"])
    }

    /// The inventory entry whose masked path ends with `name`.
    pub fn entry(&self, name: &str) -> Option<Value> {
        let inventory = self
            .daemon
            .json(&["sweep", "inventory", "--kind", "conversation"]);
        inventory["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["masked_path"].as_str().unwrap().ends_with(name))
            .cloned()
    }

    /// Read-only rows through sqlite3 (`-json`).
    pub fn query(&self, sql: &str) -> Vec<Value> {
        let mut command = Command::new("/usr/bin/sqlite3");
        command
            .env_clear()
            .args(["-readonly", "-json", "-cmd", ".timeout 10000"])
            .arg(&self.daemon.fixture.database)
            .arg(sql);
        let output = child_watchdog::output(&mut command, "sqlite3 read").unwrap();
        assert!(output.status.success(), "{output:?}");
        if output.stdout.iter().all(u8::is_ascii_whitespace) {
            Vec::new()
        } else {
            serde_json::from_slice(&output.stdout).unwrap()
        }
    }

    /// The conversation ledger row of a record path.
    pub fn ledger(&self, path: &Path) -> Value {
        let canonical = self.identity(path);
        self.query(&format!(
            "SELECT g.id,g.state,g.protection_reason,g.error_code,g.masked_path,g.gc_reason,
             g.reclaimed_allocated_bytes AS reclaimed,g.catalogue_class AS class,
             r.ownership_level AS level FROM gc_operations g
             JOIN resource_objects r ON r.id=g.resource_id
             WHERE g.ledger_kind_gc='conversation' AND r.canonical_path='{canonical}'
             ORDER BY g.rowid DESC LIMIT 1"
        ))
        .into_iter()
        .next()
        .unwrap_or(Value::Null)
    }

    /// `gc.*` audit rows of one ledger row, oldest first.
    pub fn audit(&self, ledger_id: &str) -> Vec<Value> {
        self.query(&format!(
            "SELECT event_type,json_extract(payload_redacted_json,'$.kind') AS kind,
             json_extract(payload_redacted_json,'$.reason') AS reason,
             json_extract(payload_redacted_json,'$.reclaimed_bytes') AS reclaimed
             FROM audit_events WHERE entity_id='{ledger_id}' AND event_type LIKE 'gc.%'
             ORDER BY rowid"
        ))
    }

    /// A process that holds `file` open (prints `ready` once it does) until
    /// its standard input closes.
    pub fn holder(&self, file: &Path) -> native::OwnedChild {
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .current_dir(&self.home)
            .args(["-c", r#"exec 3< "$0"; echo ready; read _; exit 0"#])
            .arg(file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = native::OwnedChild::new(command.spawn().unwrap());
        ready(&mut child);
        child
    }

    /// Every regular file under HOME (relative path, bytes).
    pub fn home_files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = Vec::new();
        walk(&self.home, &self.home, &mut files);
        files.sort();
        files
    }

    /// The bytes of every file the daemon owns: the database directory
    /// (database, WAL, staging) and the daemon's own stdout and stderr logs.
    pub fn daemon_bytes(&self) -> Vec<u8> {
        let mut files = Vec::new();
        let data = self.daemon.fixture.database.parent().unwrap().to_path_buf();
        walk(&data, &data, &mut files);
        for log in ["stdout", "stderr"] {
            let path = self.daemon.fixture.root.join(log);
            files.push((path.clone(), fs::read(path).unwrap_or_default()));
        }
        files.into_iter().flat_map(|(_, bytes)| bytes).collect()
    }
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<(PathBuf, Vec<u8>)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            walk(root, &path, files);
        } else if kind.is_file() {
            let bytes = fs::read(&path).unwrap_or_default();
            files.push((path.strip_prefix(root).unwrap().to_path_buf(), bytes));
        }
    }
}

/// Wait (60 s watchdog) until `observe` returns a value.
pub fn until<T>(label: &str, mut observe: impl FnMut() -> Option<T>) -> T {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        if let Some(value) = observe() {
            return value;
        }
        assert!(
            std::time::Instant::now() < end,
            "{label}: 60 s watchdog expired"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Allocated bytes of a file, read by the test before deletion.
pub fn allocated(path: &Path) -> u64 {
    fs::metadata(path).unwrap().blocks() * 512
}

/// True when `haystack` contains `needle`.
pub fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

/// True when `haystack` contains any planted marker.
pub fn leaks(haystack: &[u8]) -> Option<&'static str> {
    MARKERS
        .into_iter()
        .find(|m| haystack.windows(m.len()).any(|w| w == m.as_bytes()))
}

/// Run to exit with `input` on stdin (60 s watchdog); outputs are small.
fn with_input(command: &mut Command, input: &[u8], label: &str) -> Output {
    use std::io::Read;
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

/// Read one `ready` line from a child's piped stdout.
fn ready(child: &mut native::OwnedChild) {
    let stdout = child.child.stdout.take().unwrap();
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "ready");
}
