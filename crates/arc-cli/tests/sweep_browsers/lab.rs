//! Offline browser fixtures for the Lane B target: a Chromium-like stub and
//! a personal-profile stub on the fixture's explicit PATH (no real browser,
//! Playwright or network), managed launches through built `arcctl`, and
//! read-only sqlite3 views of the daemon's records. Every wait observes
//! state under a 60 s watchdog; every background child is owned and
//! stopped on drop.
#![allow(dead_code)] // Each test uses the subset it needs.
use crate::{child_watchdog, instrumentation, native, sweep_daemon::SweepDaemon};
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

const WATCHDOG: Duration = Duration::from_secs(60);

/// Both stubs run `/bin/bash` directly: macOS `/bin/sh` is a shim that
/// re-execs the selected shell, which changes the managed child's
/// executable after the wrapper recorded it (an identity mismatch the
/// wrapper rightly refuses to signal).
///
/// Writes a Chromium-like profile (cookies, Local Storage, IndexedDB, cache,
/// a `*.db` file and a `SingletonLock` naming its own PID) and, with
/// `--output-dir`, a trace, a video and a HAR. `--serve` keeps running
/// (at most 60 s) until SIGTERM, whatever happens to the profile; its TERM
/// trap first writes `<profile>.term` (outside the profile): `present` when
/// the profile's cookies still existed at the signal, else `absent`, and
/// then dies of SIGTERM.
pub const CHROMIUM_STUB: &str = r#"#!/bin/bash
dir=; out=; mode=create
while [ $# -gt 0 ]; do
  case "$1" in
    --user-data-dir=*) dir=${1#*=} ;;
    --user-data-dir) shift; dir=$1 ;;
    --output-dir=*) out=${1#*=} ;;
    --output-dir) shift; out=$1 ;;
    --serve) mode=serve ;;
  esac
  shift
done
if [ -n "$dir" ]; then
  d="$dir/Default"
  mkdir -p "$d/Local Storage/leveldb" "$d/IndexedDB/https_app.example_0.indexeddb.leveldb" "$d/Cache/Cache_Data"
  if [ ! -f "$d/Cookies" ]; then
    printf 'cookie-db' > "$d/Cookies"
    printf 'local-storage' > "$d/Local Storage/leveldb/000003.log"
    printf 'indexed-db' > "$d/IndexedDB/https_app.example_0.indexeddb.leveldb/000003.log"
    dd if=/dev/zero of="$d/Cache/Cache_Data/data_1" bs=4096 count=16 2>/dev/null
    printf 'sqlite' > "$d/heavy_ad_intervention_opt_out.db"
  fi
  ln -sfn "arc-fixture-$$" "$dir/SingletonLock"
fi
if [ -n "$out" ]; then
  mkdir -p "$out"
  printf 'trace' > "$out/trace.zip"
  printf 'video' > "$out/video.webm"
  printf '{"log":{}}' > "$out/session.har"
fi
if [ "$mode" = serve ]; then
  on_term() {
    if [ -f "$dir/Default/Cookies" ]; then echo present; else echo absent; fi > "${dir}.term"
    trap - TERM
    kill -TERM $$
  }
  trap on_term TERM
  i=0
  while [ $i -lt 600 ]; do sleep 0.1; i=$((i+1)); done
fi
exit 0
"#;

/// A default-profile Chrome: no `--user-data-dir`; writes the personal
/// profile under `HOME` and keeps running (at most 60 s) until
/// `$HOME/stop-personal` exists.
pub const PERSONAL_STUB: &str = r#"#!/bin/bash
root="$HOME/Library/Application Support/Google/Chrome"
mkdir -p "$root/Default"
printf 'personal-cookies' > "$root/Default/Cookies"
printf '{"profile":{}}' > "$root/Local State"
ln -sfn "arc-personal-$$" "$root/SingletonLock"
echo ready
i=0
while [ $i -lt 600 ] && [ ! -e "$HOME/stop-personal" ]; do sleep 0.1; i=$((i+1)); done
exit 0
"#;

pub struct Lab {
    pub daemon: SweepDaemon,
    /// Canonical fixture HOME.
    pub home: PathBuf,
    pub stub: PathBuf,
    pub personal_stub: PathBuf,
}

impl Lab {
    pub fn start() -> Self {
        Self::with(SweepDaemon::prepare())
    }

    pub fn with(prepared: SweepDaemon) -> Self {
        let stub = prepared.stub("chromium-stub", CHROMIUM_STUB);
        let personal_stub = prepared.stub("chrome-personal-stub", PERSONAL_STUB);
        fs::create_dir_all(prepared.home.join("agent")).unwrap();
        let home = fs::canonicalize(&prepared.home).unwrap();
        Self {
            daemon: prepared.start(),
            home,
            stub,
            personal_stub,
        }
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.home.join("agent").join(relative)
    }

    /// Built `arcctl` with the fixture's isolated environment, not started.
    pub fn command(&self, args: &[&str]) -> Command {
        let d = &self.daemon;
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &d.home)
            .env("PATH", &d.path)
            .env(arc_core::ARC_SOCKET_PATH, &d.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &d.fixture.database)
            .current_dir(&d.home)
            .args(args);
        instrumentation::forward(&mut command);
        command
    }

    pub fn ok(&self, args: &[&str]) -> String {
        let output = self.daemon.arcctl(args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        SweepDaemon::stdout(&output)
    }

    /// `/bin/sh -c <script> arcctl exec -- <stub> <args>` with the fixture's
    /// isolated environment: the shell is the run's launching session.
    fn launcher(&self, script: &str, args: &[String]) -> Command {
        let d = &self.daemon;
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("HOME", &d.home)
            .env("PATH", &d.path)
            .env(arc_core::ARC_SOCKET_PATH, &d.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &d.fixture.database)
            .current_dir(&d.home)
            .args(["-c", script, env!("CARGO_BIN_EXE_arcctl"), "exec", "--"])
            .arg(&self.stub)
            .args(args);
        instrumentation::forward(&mut command);
        command
    }

    /// One managed stub run through `arcctl exec` from a launching session
    /// that ends with it; the stub exits after writing its files.
    pub fn browser(&self, args: &[String]) -> Output {
        let mut command = self.launcher(r#""$0" "$@"; status=$?; exit $status"#, args);
        let output = child_watchdog::output(&mut command, "managed browser stub").unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        output
    }

    /// The same run from a launching session that stays alive (prints
    /// `ready` after the run) until its standard input closes.
    pub fn live_session_browser(&self, args: &[String]) -> native::OwnedChild {
        let script = r#""$0" "$@" >/dev/null 2>&1 || exit 1; echo ready; read _"#;
        let mut command = self.launcher(script, args);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = native::OwnedChild::new(command.spawn().unwrap());
        ready(&mut child);
        child
    }

    /// `--user-data-dir=<path>` for a stub run.
    pub fn profile_arg(path: &Path) -> String {
        format!("--user-data-dir={}", path.display())
    }

    /// `sweep run --now --kind browser --json`: the pass result.
    pub fn run(&self) -> Value {
        let line = self.ok(&["sweep", "run", "--now", "--kind", "browser", "--json"]);
        let value: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(value["kind"], "browser", "{value}");
        value["result"].clone()
    }

    /// A pass that must delete exactly `n` profiles; on failure the
    /// recorded browser history explains why.
    pub fn deletes(&self, n: u64) -> Value {
        let result = self.run();
        if result["deleted"] != n {
            let history = self.daemon.json(&["sweep", "history", "--kind", "browser"]);
            panic!("expected {n} deleted: {result}; history: {history}");
        }
        result
    }

    pub fn inventory(&self) -> Value {
        self.daemon
            .json(&["sweep", "inventory", "--kind", "browser"])
    }

    /// The inventory entry whose masked path ends with `suffix`.
    pub fn entry(&self, suffix: &str) -> Option<Value> {
        let inventory = self.inventory();
        inventory["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["masked_path"].as_str().unwrap().ends_with(suffix))
            .cloned()
    }

    pub fn metrics(&self) -> Value {
        self.daemon.json(&["sweep", "metrics"])
    }

    /// `gc.skipped.protected` from `sweep metrics` (MET-030, zero-omitted).
    pub fn skipped_protected(&self) -> u64 {
        self.metrics()["gc.skipped.protected"].as_u64().unwrap_or(0)
    }

    pub fn switch(&self, key: &str, on: bool) {
        self.ok(&["switch", "set", key, if on { "on" } else { "off" }]);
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

    /// The browser ledger row (state, protection, reclaimed, id) of a path.
    pub fn ledger(&self, path: &Path) -> Value {
        let rows = self.query(&format!(
            "SELECT g.id,g.state,g.protection_reason,g.gc_reason,g.masked_path,g.reclaimed_allocated_bytes AS reclaimed,
             r.canonical_file_identity AS identity,g.catalogue_class AS class,r.ownership_level AS level,r.resource_type FROM gc_operations g JOIN resource_objects r ON r.id=g.resource_id
             WHERE g.ledger_kind_ext='browser' AND r.canonical_path='{}'
             ORDER BY g.rowid DESC LIMIT 1",
            path.display()
        ));
        rows.into_iter().next().unwrap_or(Value::Null)
    }

    /// The `device:inode` identity of a path, read before it is removed.
    pub fn identity(path: &Path) -> String {
        let metadata = fs::symlink_metadata(path).unwrap();
        format!("{}:{}", metadata.dev(), metadata.ino())
    }

    /// The ledger row of a removed agent profile: VERIFIED, carrying its
    /// delete reason, its masked path and the file identity the profile
    /// had before removal (NFR-025).
    pub fn verified_row(&self, path: &Path, identity: &str) -> Value {
        let row = self.ledger(path);
        assert_eq!(row["state"], "VERIFIED", "{row}");
        assert_eq!(row["identity"], identity, "{row}");
        assert_eq!(
            row["gc_reason"], "agent-owned browser profile of ended sessions",
            "{row}"
        );
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(
            row["masked_path"]
                .as_str()
                .is_some_and(|m| m.ends_with(name)),
            "{row}"
        );
        row
    }

    /// `gc.*` audit rows of one ledger row, oldest first.
    pub fn audit(&self, ledger_id: &str) -> Vec<Value> {
        self.query(&format!(
            "SELECT id,event_type,json_extract(payload_redacted_json,'$.kind') AS kind,
             json_extract(payload_redacted_json,'$.reason') AS reason,
             json_extract(payload_redacted_json,'$.reclaimed_bytes') AS reclaimed
             FROM audit_events WHERE entity_id='{ledger_id}' AND event_type LIKE 'gc.%'
             ORDER BY rowid"
        ))
    }

    pub fn births(&self) -> u64 {
        self.query("SELECT count(*) AS n FROM resource_births WHERE sweep_kind='browser'")[0]["n"]
            .as_u64()
            .unwrap()
    }

    /// Wait (60 s watchdog) until `observe` returns a value.
    pub fn until<T>(label: &str, mut observe: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + WATCHDOG;
        loop {
            if let Some(value) = observe() {
                return value;
            }
            assert!(Instant::now() < end, "{label}: 60 s watchdog expired");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// A process that holds `file` open (and prints `ready` once it does)
    /// until its standard input closes.
    pub fn holder(&self, file: &Path) -> native::OwnedChild {
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .current_dir(&self.daemon.home)
            .args(["-c", r#"exec 3< "$0"; echo ready; read _"#])
            .arg(file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = native::OwnedChild::new(command.spawn().unwrap());
        ready(&mut child);
        child
    }

    /// The default-profile Chrome stub running under `arcctl exec` without
    /// `--user-data-dir`.
    pub fn personal_browser(&self) -> native::OwnedChild {
        let stub = self.personal_stub.to_str().unwrap().to_owned();
        let mut command = self.command(&["exec", "--", &stub]);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = native::OwnedChild::new(command.spawn().unwrap());
        ready(&mut child);
        child
    }

    /// An orphan browser: a registered managed `--serve` stub whose launching
    /// session (`/bin/sh`) has ended. The returned guard holds the stub's PID
    /// and the (already exited) launcher.
    pub fn orphan(&self, profile: &Path) -> Stray {
        let mut command = Command::new("/bin/sh");
        let d = &self.daemon;
        command
            .env_clear()
            .env("HOME", &d.home)
            .env("PATH", &d.path)
            .env(arc_core::ARC_SOCKET_PATH, &d.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &d.fixture.database)
            .current_dir(&d.home)
            .args([
                "-c",
                r#""$0" exec -- "$1" "$2" --serve </dev/null >/dev/null 2>&1 & read _"#,
            ])
            .arg(env!("CARGO_BIN_EXE_arcctl"))
            .arg(&self.stub)
            .arg(Self::profile_arg(profile))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        instrumentation::forward(&mut command);
        let mut launcher = native::OwnedChild::new(command.spawn().unwrap());
        Self::until("orphan registered with the Reaper", || {
            let rows = self.query(
                "SELECT 1 FROM resource_objects WHERE resource_type='MANAGED_PROCESS'
                 AND ownership_level='PROVEN' AND state='TRACKED'",
            );
            (!rows.is_empty() && lock_pid(profile).is_some_and(alive)).then_some(())
        });
        drop(launcher.child.stdin.take());
        child_watchdog::wait_child(&mut launcher.child, "orphan launcher").unwrap();
        Stray {
            pid: lock_pid(profile).unwrap(),
            _launcher: launcher,
        }
    }

    /// A `--serve` stub started directly, outside `arcctl` (no birth, no
    /// lease, no wrapper), holding the live `SingletonLock` of `profile`.
    pub fn unregistered_browser(&self, profile: &Path) -> native::OwnedChild {
        let mut command = Command::new(&self.stub);
        command
            .env_clear()
            .env("HOME", &self.daemon.home)
            .env("PATH", &self.daemon.path)
            .current_dir(&self.daemon.home)
            .arg(Self::profile_arg(profile))
            .arg("--serve")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = native::OwnedChild::new(command.spawn().unwrap());
        let pid = i32::try_from(child.child.id()).unwrap();
        Self::until("the unregistered browser holds the lock", || {
            (lock_pid(profile) == Some(pid)).then_some(())
        });
        child
    }

    /// The wrapper's recorded outcome of the managed child `pid`, once the
    /// wrapper's wait wrote it.
    pub fn child_outcome(&self, pid: i32) -> Option<Value> {
        self.query(&format!(
            "SELECT outcome_kind,signal FROM job_lifecycle WHERE child_pid={pid}
             AND outcome_kind IS NOT NULL"
        ))
        .into_iter()
        .next()
    }

    /// An existing directory that no command created: its contents, then a
    /// birth time and mtime of 2020-01-01 (macOS moves the birth time back
    /// with an earlier mtime), so a later `--user-data-dir` run finds it
    /// older than itself.
    pub fn existing_directory(&self, relative: &str, bytes: usize) -> PathBuf {
        let dir = self.path(relative);
        fs::create_dir_all(dir.join("Default")).unwrap();
        fs::write(dir.join("Default/Cookies"), b"user-cookies").unwrap();
        fs::write(dir.join("Default/History"), vec![5u8; bytes]).unwrap();
        let old = std::time::UNIX_EPOCH + Duration::from_secs(1_577_836_800);
        fs::File::open(&dir).unwrap().set_modified(old).unwrap();
        let born = fs::metadata(&dir).unwrap().created().unwrap();
        assert!(born <= old, "the directory predates the command");
        dir
    }
}

/// A browser stub whose wrapper outlives its launcher: SIGKILLed on drop if
/// it still runs, so no stub survives a failing test.
pub struct Stray {
    pub pid: i32,
    _launcher: native::OwnedChild,
}

impl Drop for Stray {
    fn drop(&mut self) {
        if alive(self.pid) {
            // SAFETY: a plain signal to the fixture's own stub.
            unsafe { libc::kill(self.pid, libc::SIGKILL) };
        }
    }
}

/// Files under `root` that must all exist.
pub fn assert_files(root: &Path, files: &[&str]) {
    for file in files {
        assert!(
            root.join(file).is_file(),
            "{} missing",
            root.join(file).display()
        );
    }
}

/// Read one `ready` line from a child's piped stdout.
fn ready(child: &mut native::OwnedChild) {
    let stdout = child.child.stdout.take().unwrap();
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "ready");
}

/// The PID a `SingletonLock` names.
pub fn lock_pid(profile: &Path) -> Option<i32> {
    let target = fs::read_link(profile.join("SingletonLock")).ok()?;
    target.to_str()?.rsplit_once('-')?.1.parse().ok()
}

pub fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks existence.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Every file of the profile the stub writes, and of its artifacts.
pub const PROFILE_FILES: [&str; 5] = [
    "Default/Cookies",
    "Default/Local Storage/leveldb/000003.log",
    "Default/IndexedDB/https_app.example_0.indexeddb.leveldb/000003.log",
    "Default/Cache/Cache_Data/data_1",
    "Default/heavy_ad_intervention_opt_out.db",
];
pub const ARTIFACT_FILES: [&str; 3] = ["trace.zip", "video.webm", "session.har"];
