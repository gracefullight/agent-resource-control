//! The Lane A fixture: a [`PolicyDaemon`] (real `arc-daemon`, cleared
//! environment, temporary HOME, explicit PATH, socket and database paths)
//! plus an explicit launchctl stub that records its argv, fixture vendor
//! configuration holding other products' hooks and unrelated settings, and
//! fixture project, browser-profile and transcript files. Never the
//! account's LaunchAgents, launchctl domain, vendor configuration or
//! keychain.
use crate::{child_watchdog, instrumentation, policy_daemon::PolicyDaemon};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, Instant},
};

pub const LABEL: &str = "dev.arc.daemon";
/// Injected into a managed job's argv; never in a diagnostic.
pub const ARGV_SECRET: &str = "ARC_FIXTURE_ARGV_SECRET_7f3a91";
/// The fixture transcript's conversation text; never in a diagnostic.
pub const CONVERSATION: &str = "ARC_FIXTURE_CONVERSATION please refactor the billing module";

/// Another product's Claude Code hook and the user's unrelated settings.
pub const CLAUDE_SETTINGS: &[u8] = b"{\n  \"model\": \"opus\",\n  \"theme\": \"dark\",\n  \"hooks\": {\n    \"PreToolUse\": [\n      {\"matcher\": \"Bash\", \"hooks\": [{\"type\": \"command\", \"command\": \"/opt/other-product/guard --strict\"}]}\n    ]\n  }\n}\n";
pub const CURSOR_HOOKS: &[u8] =
    b"{\"version\":1,\"hooks\":{\"beforeShellExecution\":[{\"command\":\"other-cursor-hook\"}]}}\n";

/// The files every test seeds, relative to HOME.
pub const SEEDED: &[(&str, &[u8])] = &[
    (".claude/settings.json", CLAUDE_SETTINGS),
    (".cursor/hooks.json", CURSOR_HOOKS),
    (".codex/config.toml", b"model = \"o4\"\n[notify]\ncommand = \"other-notify\"\n"),
    (".claude/projects/-Users-fixture-app/session.jsonl", b"{\"role\":\"user\",\"content\":\"ARC_FIXTURE_CONVERSATION please refactor the billing module\"}\n"),
    ("projects/app/src/main.rs", b"fn main() {}\n"),
    ("projects/app/target/debug/app.d", b"dep-info\n"),
    ("Library/Application Support/Google/Chrome/Default/Preferences", b"{\"profile\":{\"name\":\"Person 1\"}}\n"),
    ("Library/Application Support/OtherApp/state.json", b"{\"open\":true}\n"),
    ("Library/LaunchAgents/com.example.other.plist", b"<plist version=\"1.0\"><dict><key>Label</key><string>com.example.other</string></dict></plist>\n"),
];

pub struct Rig {
    pub daemon: PolicyDaemon,
    pub log: PathBuf,
}

/// A refusing launchctl: `bootstrap` exits 5 as launchctl does for an
/// I/O error.
pub const REFUSE_BOOTSTRAP: &str = "refuse-bootstrap";
/// A launchctl whose first `bootout` exits 5 and later ones succeed.
pub const REFUSE_FIRST_BOOTOUT: &str = "refuse-first-bootout";

impl Rig {
    pub fn new(daemon: PolicyDaemon) -> Self {
        let log = daemon.fixture.root.join("launchctl.log");
        let rig = Self { daemon, log };
        for (path, bytes) in SEEDED {
            let path = rig.home().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        rig.launchctl("accept");
        rig
    }

    pub fn home(&self) -> &Path {
        &self.daemon.home
    }

    pub fn root(&self) -> &Path {
        &self.daemon.fixture.root
    }

    pub fn plist(&self) -> PathBuf {
        self.home()
            .join(format!("Library/LaunchAgents/{LABEL}.plist"))
    }

    pub fn prefix(&self) -> PathBuf {
        self.home().join("Library/Application Support/arc/bin")
    }

    pub fn state(&self) -> PathBuf {
        self.daemon.database().with_file_name("setup-state.json")
    }

    /// (Re)write the launchctl stub: it appends its argv to the log, then
    /// behaves as `mode` says.
    pub fn launchctl(&self, mode: &str) -> PathBuf {
        let log = self.log.display();
        let flag = self
            .root()
            .join("bootout-refused-once")
            .display()
            .to_string();
        let behaviour = match mode {
            REFUSE_BOOTSTRAP => "[ \"$1\" = bootstrap ] && { echo 'Bootstrap failed: 5: Input/output error' >&2; exit 5; }".to_owned(),
            REFUSE_FIRST_BOOTOUT => format!(
                "if [ \"$1\" = bootout ] && [ ! -e '{flag}' ]; then : > '{flag}'; echo 'Boot-out failed: 5: Input/output error' >&2; exit 5; fi"
            ),
            _ => String::new(),
        };
        self.daemon.stub(
            "launchctl",
            &format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{log}'\n{behaviour}\nexit 0\n"),
        )
    }

    /// Every launchctl call so far, one argv per line.
    pub fn launchctl_calls(&self) -> Vec<String> {
        fs::read_to_string(&self.log)
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// A built `arcctl` command with the explicit launchctl stub.
    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = self.daemon.arcctl_command(args);
        command.env("ARC_LAUNCHCTL", self.daemon.bin.join("launchctl"));
        command
    }

    pub fn arcctl(&self, args: &[&str]) -> Output {
        child_watchdog::output(
            &mut self.command(args),
            &format!("arcctl {}", args.join(" ")),
        )
        .unwrap()
    }

    /// `arcctl <args>` on a pseudo-terminal (`/usr/bin/script`): `answer`
    /// is typed only after the `[y/N]` prompt is observed in the output,
    /// and the terminal stays open until arcctl exits.
    pub fn interactive(&self, answer: &str, args: &[&str]) -> Output {
        let out = self.root().join("interactive.out");
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", &self.daemon.path)
            .env(arc_core::ARC_SOCKET_PATH, &self.daemon.fixture.socket)
            .env(arc_core::ARC_DB_PATH, self.daemon.database())
            .env("ARC_LAUNCHCTL", self.daemon.bin.join("launchctl"))
            .current_dir(self.home())
            .arg("-c")
            .arg(INTERACTIVE)
            .arg("interactive")
            .arg(&out)
            .arg(answer)
            .arg(env!("CARGO_BIN_EXE_arcctl"))
            .args(args);
        instrumentation::forward(&mut command);
        child_watchdog::output(&mut command, &format!("script arcctl {}", args.join(" "))).unwrap()
    }
}

/// Run `script` with its input on a pipe from a writer that types the
/// answer once the prompt (or an early exit) is observed, and keeps the
/// terminal input open until script has exited.
const INTERACTIVE: &str = r#"out=$1; answer=$2; shift 2
rm -f "$out" "$out.done"; : > "$out"
{
  until grep -q '\[y/N\]' "$out" || [ -e "$out.done" ]; do sleep 0.01; done
  printf '%s\n' "$answer"
  until [ -e "$out.done" ]; do sleep 0.01; done
} | { /usr/bin/script -q /dev/null "$@" > "$out" 2>&1; echo "$?" > "$out.done"; }
status=$(cat "$out.done"); cat "$out"; rm -f "$out" "$out.done"; exit "$status""#;

pub fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// Every entry below `root` (a directory as `None`), symlinks not followed.
pub fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    walk(root, root, &mut found);
    found
}

fn walk(root: &Path, dir: &Path, found: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let relative = path.strip_prefix(root).unwrap().to_path_buf();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            found.insert(relative, None);
            walk(root, &path, found);
        } else if kind.is_symlink() {
            found.insert(
                relative,
                Some(
                    fs::read_link(&path)
                        .unwrap()
                        .into_os_string()
                        .into_encoded_bytes(),
                ),
            );
        } else {
            found.insert(relative, Some(fs::read(&path).unwrap()));
        }
    }
}

/// The plist `setup install` must write for this fixture.
pub fn expected_plist(rig: &Rig) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \t<key>Label</key>\n\t<string>{LABEL}</string>\n\
         \t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t</array>\n\
         \t<key>RunAtLoad</key>\n\t<true/>\n\
         \t<key>ProcessType</key>\n\t<string>Background</string>\n\
         \t<key>EnvironmentVariables</key>\n\t<dict>\n\
         \t\t<key>ARC_DB_PATH</key>\n\t\t<string>{}</string>\n\
         \t\t<key>ARC_SOCKET_PATH</key>\n\t\t<string>{}</string>\n\
         \t\t<key>ARC_LAUNCHCTL</key>\n\t\t<string>{}</string>\n\
         \t</dict>\n</dict>\n</plist>\n",
        rig.prefix().join("arc-daemon").display(),
        rig.daemon.database().display(),
        rig.daemon.fixture.socket.display(),
        rig.daemon.bin.join("launchctl").display(),
    )
}

/// `gui/<uid>` of the test process, the account's own domain.
pub fn domain() -> String {
    // SAFETY: geteuid has no preconditions.
    format!("gui/{}", unsafe { libc::geteuid() })
}

/// Whether a process whose parent is `pid` is running now.
pub fn has_child(pid: u32) -> bool {
    arc_platform::process_scan::scan()
        .processes
        .iter()
        .any(|process| process.parent_pid == pid)
}

/// The approval lines DEC-023 requires before the first write.
pub const NOTICE: &[&str] = &[
    "ARC setup notice. Nothing has been written yet.",
    "a login service (user LaunchAgent dev.arc.daemon)",
    "Measure local CPU, memory and process resources",
    "Stop processes only after an identity check, and only agent-owned jobs",
    "Delete files automatically only in ARC-owned or verified agent-owned paths.",
    "ARC never touches your projects, browser profiles, chats or other products' plugin settings.",
    "Undo: arcctl setup uninstall",
];

pub fn assert_notice(text: &str) {
    for line in NOTICE {
        assert!(text.contains(line), "{line}: {text}");
    }
}

/// The raw `setup.status` reply of the running daemon.
pub fn daemon_setup_status(rig: &Rig) -> Value {
    let mut stream = rig.daemon.fixture.connect();
    let request = arc_ipc::Request::new("setup-status", arc_ipc::setup::OPERATION_SETUP_STATUS);
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    response.result.expect("setup.status result")
}

/// The least-privilege section `arcctl status --json` prints with no daemon
/// running (exit 1, DAEMON_UNAVAILABLE).
pub fn status_section(rig: &Rig) -> Value {
    let output = rig.arcctl(&["status", "--json"]);
    assert!(!output.status.success());
    assert_eq!(stderr(&output), "DAEMON_UNAVAILABLE\n");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["daemon"], "unavailable");
    report["least_privilege"].clone()
}

pub fn least_privilege(reason: &str) -> Value {
    json!({"schema_version": 1, "mode": "least_privilege", "reduced": ["login_service"],
        "reason": reason, "recovery_command": "arcctl setup install --yes"})
}

/// Start `daemon` and return once its Meter's first post-publication hook
/// pass has returned.
///
/// Cause (round trip at `policy_daemon.rs:188`, `uninstall_consent.rs:93`):
/// "arc-daemon ready." is printed before the daemon starts its Meter. The
/// Meter publishes its first native sample and only then, on its own thread,
/// runs the hook (`arc_meter::worker`; `meter_cadence::hook`, installed before
/// that sample by `MeterWorker::start_hooked`): the job process-tree sampler,
/// then the attribution scan, whose baseline is written to
/// `.<db>.attribution/intervals.sqlite3`. So right after "ready" a
/// `meter snapshot` can still get the product's explicit `METER_UNAVAILABLE`
/// (no publication yet, `meter::response`), and that baseline write can land
/// inside a snapshot window (SQLite change counter 2 to 3, a `-journal` in the
/// earlier snapshot). Both depended on host speed. The wait ends at one of two
/// observed states, each of which exists only once that first pass returned:
/// an `attribution_frontier` row of a scanner not seen before this start (the
/// scan's last durable write), or a later Meter publication (the Meter
/// publishes again only after the hook returned). No elapsed time decides; the
/// 60 s watchdog only keeps a real hang diagnosable.
pub fn start_settled(daemon: PolicyDaemon) -> PolicyDaemon {
    let prior = scanners(daemon.database());
    let daemon = daemon.start();
    let end = Instant::now() + Duration::from_secs(60);
    let mut first = None;
    loop {
        if let Some(sequence) = meter_sequence(&daemon) {
            match first {
                None => first = Some(sequence),
                Some(earlier) if sequence > earlier => return daemon,
                Some(_) => {}
            }
        }
        if scanners(daemon.database())
            .difference(&prior)
            .next()
            .is_some()
        {
            return daemon;
        }
        assert!(
            Instant::now() < end,
            "watchdog: the daemon's first Meter hook pass did not finish within 60 s \
             (first published sequence: {first:?})"
        );
        // Poll interval between observations, not a wait budget.
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The published Meter sequence, or `None` before the first publication.
fn meter_sequence(daemon: &PolicyDaemon) -> Option<u64> {
    let request = arc_ipc::meter::snapshot_request("setup-lifecycle-settled");
    let mut stream = daemon.fixture.connect();
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    if response.status == arc_ipc::STATUS_OK {
        let result = response.result.as_ref().expect("meter snapshot result");
        let snapshot = arc_ipc::meter::decode_snapshot(result).expect("valid meter snapshot");
        return Some(snapshot.sequence);
    }
    assert_eq!(
        response.error.as_ref().map(|error| error.code.as_str()),
        Some(arc_ipc::meter::ERROR_METER_UNAVAILABLE),
        "{response:?}"
    );
    None
}

/// The daemon's attribution interval store,
/// `<parent>/.<db>.attribution/intervals.sqlite3`
/// (`arc_storage::attribution::IntervalStore::beside`).
pub fn interval_store(database: &Path) -> PathBuf {
    let name = database.file_name().unwrap().to_str().unwrap();
    database
        .parent()
        .unwrap()
        .join(format!(".{name}.attribution"))
        .join("intervals.sqlite3")
}

/// Scanner ids with a durable attribution frontier. Read only: a missing,
/// busy or unreadable store is simply not yet observed; nothing is created.
fn scanners(database: &Path) -> BTreeSet<String> {
    let store = interval_store(database);
    if !store.is_file() {
        return BTreeSet::new();
    }
    match Command::new("/usr/bin/sqlite3")
        .args(["-readonly", "-cmd", ".timeout 1000"])
        .arg(&store)
        .arg("SELECT scanner FROM attribution_frontier;")
        .output()
    {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => BTreeSet::new(),
    }
}
