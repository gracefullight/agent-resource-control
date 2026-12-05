//! The Lane B rig: a real daemon with explicit internal limits, the sweep
//! clock seam and the cache trace seam; fixture builds run through built
//! `arcctl exec -- cargo build` in folders under the temporary HOME, where
//! the fixture `cargo` on PATH creates the cache directories it is told to.
//!
//! Ages come from the sweep clock (`ARC_SWEEP_CLOCK_SHIFT_FILE`), never from
//! backdated files: on macOS an mtime set before a directory's birth time
//! also moves the birth time, which would erase the tracked-run evidence.
#![allow(dead_code)] // Each test uses the subset it needs.
use crate::{
    child_watchdog, instrumentation,
    lab::{self, Lab},
    native,
    sweep_daemon::SweepDaemon,
};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

pub const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// Free bytes no volume reaches: any reading is "low".
pub const ALWAYS_LOW: u64 = 9_007_199_254_740_991;

/// The fixture build tool: optionally holds until released (a running
/// build holding the Build permit), then creates each directory named in
/// `FIXTURE_MAKE` with a 64 KiB file.
const CARGO: &str = "#!/bin/sh
if [ -n \"$HOLD_UNTIL\" ]; then
  : > \"$HOLD_READY\"
  while [ ! -e \"$HOLD_UNTIL\" ]; do /bin/sleep 0.05; done
fi
for d in $FIXTURE_MAKE; do
  /bin/mkdir -p \"$d\" && /usr/bin/head -c 65536 /dev/zero > \"$d/blob.$$\"
done
exit 0
";

pub struct Rig {
    pub lab: Lab,
    pub trace: PathBuf,
    pub limits: PathBuf,
    pub shift: PathBuf,
}

impl Rig {
    /// A daemon on the production cadence (no tick during the test).
    pub fn start() -> Self {
        Self::configured(false, 0)
    }

    /// A daemon whose sweep cadence ticks every 50 ms, with the sweep clock
    /// `days` ahead from before the first tick, so the scheduled pass stays
    /// a day away and only Disk Pressure can start one early.
    pub fn cadence_aged(days: u64) -> Self {
        Self::configured(true, days)
    }

    fn configured(cadence: bool, days: u64) -> Self {
        let prepared = SweepDaemon::prepare();
        prepared.stub("cargo", CARGO);
        let root = prepared.fixture.root.clone();
        let (trace, limits, shift) = (
            root.join("cache-trace.jsonl"),
            root.join("limits.json"),
            root.join("clock-shift"),
        );
        // No Disk Pressure until a test lowers the free-space reading.
        fs::write(&limits, r#"{"disk_pressure_free_bytes": 0}"#).unwrap();
        fs::write(&shift, (days * DAY_MS).to_string()).unwrap();
        let mut prepared = prepared
            .with_env("ARC_SWEEP_CACHE_TRACE_FILE", &trace)
            .with_env("ARC_SWEEP_LIMITS_FILE", &limits)
            .with_env("ARC_SWEEP_CLOCK_SHIFT_FILE", &shift);
        if cadence {
            prepared = prepared.with_env("ARC_RETENTION_INTERVAL_MS", "100");
        }
        Self {
            lab: Lab::from(prepared),
            trace,
            limits,
            shift,
        }
    }

    pub fn daemon(&self) -> &SweepDaemon {
        &self.lab.daemon
    }

    pub fn home(&self) -> &Path {
        &self.lab.daemon.home
    }

    /// A canonical folder under HOME.
    pub fn folder(&self, name: &str) -> PathBuf {
        let path = self.home().join(name);
        fs::create_dir_all(&path).unwrap();
        fs::canonicalize(path).unwrap()
    }

    /// Move the sweep clock `days` ahead of the wall clock.
    pub fn age_days(&self, days: u64) {
        fs::write(&self.shift, (days * DAY_MS).to_string()).unwrap();
    }

    /// Replace the internal limits file (a JSON object).
    pub fn set_limits(&self, json: &str) {
        fs::write(&self.limits, json).unwrap();
    }

    /// `arcctl exec -- cargo build` in `dir` with extra environment.
    pub fn build_command(&self, dir: &Path, make: &[&str], extra: &[(&str, &Path)]) -> Command {
        let daemon = self.daemon();
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .env_clear()
            .env("HOME", &daemon.home)
            .env("PATH", &daemon.path)
            .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &daemon.fixture.database)
            .env("FIXTURE_MAKE", make.join(" "))
            .current_dir(dir)
            .args(["exec", "--", "cargo", "build"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        for (name, value) in extra {
            command.env(name, value);
        }
        instrumentation::forward(&mut command);
        command
    }

    /// One tracked build in `dir` that creates `make`; returns once its
    /// birth is recorded.
    pub fn build(&self, dir: &Path, make: &[&str]) {
        let births = self.births(dir);
        let mut command = self.build_command(dir, make, &[]);
        let output: Output =
            child_watchdog::output(&mut command, "arcctl exec cargo build").unwrap();
        assert!(output.status.success(), "{output:?}");
        for name in make {
            assert!(dir.join(name).is_dir(), "{name} in {dir:?}");
        }
        lab::wait("the build's birth is recorded", &mut || {
            self.births(dir) > births
        });
    }

    /// Recorded `cache` births of the scope `dir`.
    pub fn births(&self, dir: &Path) -> u64 {
        self.sql(&format!(
            "SELECT count(*) FROM resource_births_gc b JOIN resource_objects r ON r.id=b.resource_id
             WHERE b.sweep_kind='cache' AND r.resource_type='cache_scope'
             AND r.canonical_path='{}'",
            dir.display()
        ))
        .trim()
        .parse()
        .unwrap()
    }

    pub fn json(&self, args: &[&str]) -> Value {
        self.daemon().json(args)
    }

    pub fn text(&self, args: &[&str]) -> String {
        self.lab.ok(args)
    }

    /// `arcctl sweep run --now --kind cache --json`: the pass result.
    pub fn run(&self) -> Value {
        self.json(&["sweep", "run", "--now", "--kind", "cache"])["result"].clone()
    }

    /// `arcctl sweep scan --kind cache --json`: its one result line.
    pub fn scan(&self) -> Value {
        let output = self
            .daemon()
            .arcctl(&["sweep", "scan", "--kind", "cache", "--json"]);
        assert!(output.status.success(), "{output:?}");
        let text = SweepDaemon::stdout(&output);
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 1, "{text}");
        assert_eq!(lines[0]["kind"], "cache", "{text}");
        lines[0]["result"].clone()
    }

    pub fn inventory(&self) -> String {
        self.text(&["sweep", "inventory", "--kind", "cache"])
    }

    /// The Activity row of `path` (by its masked suffix).
    pub fn entry(&self, path: &Path) -> Value {
        let suffix = suffix(path);
        let history = self.json(&["sweep", "history", "--kind", "cache", "--limit", "200"]);
        history["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["masked_path"].as_str().unwrap().ends_with(&suffix))
            .cloned()
            .unwrap_or_else(|| panic!("no history row for {path:?}: {history}"))
    }

    pub fn reason(&self, path: &Path) -> Option<String> {
        self.entry(path)["protection_reason"]
            .as_str()
            .map(str::to_owned)
    }

    pub fn set_switch(&self, key: &str, on: bool) {
        self.lab.set_switch(key, on);
    }

    pub fn sql(&self, query: &str) -> String {
        self.lab.sql(query)
    }

    /// The masked paths of the cache deletes in the order they started.
    pub fn delete_order(&self) -> Vec<String> {
        self.sql(
            "SELECT json_extract(payload_redacted_json,'$.masked_path') FROM audit_events
             WHERE event_type='gc.delete.started'
             AND json_extract(payload_redacted_json,'$.kind')='cache' ORDER BY rowid",
        )
        .lines()
        .map(str::to_owned)
        .collect()
    }

    /// The `gc.*` audit classes of the ledger row of `path`, oldest first.
    pub fn audit_classes(&self, path: &Path) -> Vec<String> {
        self.sql(&format!(
            "SELECT event_type FROM audit_events WHERE event_type LIKE 'gc.%'
             AND json_extract(payload_redacted_json,'$.kind')='cache'
             AND json_extract(payload_redacted_json,'$.masked_path') LIKE '%{}' ORDER BY rowid",
            suffix(path)
        ))
        .lines()
        .map(str::to_owned)
        .collect()
    }

    /// Every complete trace line, parsed (a line still being appended is
    /// left for the next read).
    pub fn trace(&self) -> Vec<Value> {
        let text = fs::read_to_string(&self.trace).unwrap_or_default();
        let complete = text.rfind('\n').map_or("", |end| &text[..end]);
        complete
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// The trace lines of one event.
    pub fn events(&self, event: &str) -> Vec<Value> {
        self.trace()
            .into_iter()
            .filter(|line| line["event"] == event)
            .collect()
    }

    /// Wait (observed state, 60 s watchdog) for a trace condition.
    pub fn wait_trace(&self, label: &str, mut done: impl FnMut(&[Value]) -> bool) {
        lab::wait(label, &mut || done(&self.trace()));
    }

    /// Stop and start the daemon on the same database with the same
    /// explicit configuration (a restart).
    pub fn restart(&mut self) {
        let daemon = &mut self.lab.daemon;
        daemon.stop();
        let _ = fs::remove_file(daemon.fixture.root.join("runtime.json"));
        let mut command = daemon.fixture.command();
        command.env_clear();
        daemon.fixture.configure(&mut command);
        command
            .env("HOME", &daemon.home)
            .env("XDG_CONFIG_HOME", daemon.home.join(".config"))
            .env("PATH", &daemon.path)
            .env(
                "ARC_PLUGINS_SYSTEM_ROOT",
                daemon.fixture.root.join("system"),
            );
        for (name, value) in &daemon.env {
            command.env(name, value);
        }
        instrumentation::forward(&mut command);
        let mut process = native::OwnedChild::new(command.spawn().unwrap());
        daemon.fixture.wait_for(&mut process, "arc-daemon ready.");
        daemon.process = Some(process);
    }

    /// A write to the daemon's database while it is stopped.
    pub fn sql_write(&self, query: &str) {
        let mut command = Command::new("/usr/bin/sqlite3");
        command
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", "/usr/bin:/bin")
            .args(["-cmd", ".timeout 10000"])
            .arg(&self.lab.daemon.fixture.database)
            .arg(query)
            .stdin(Stdio::null());
        instrumentation::forward(&mut command);
        let output = child_watchdog::output(&mut command, "sqlite3 write").unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

/// The masked-path suffix of `path`: its last two components.
pub fn suffix(path: &Path) -> String {
    let name = path.file_name().unwrap().to_str().unwrap();
    let parent = path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    format!("/{parent}/{name}")
}

/// Allocated bytes (`st_blocks` x 512, each inode once) under `root`.
pub fn allocated(root: &Path) -> u64 {
    let mut seen = HashSet::new();
    let mut total = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let metadata = fs::symlink_metadata(&path).unwrap();
        if seen.insert((metadata.dev(), metadata.ino())) {
            total += metadata.blocks() * 512;
        }
        if metadata.is_dir() {
            for entry in fs::read_dir(&path).unwrap() {
                stack.push(entry.unwrap().path());
            }
        }
    }
    total
}

/// Every file under `root` with its bytes, for a byte-for-byte comparison.
pub fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        if fs::symlink_metadata(&path).unwrap().is_dir() {
            for entry in fs::read_dir(&path).unwrap() {
                stack.push(entry.unwrap().path());
            }
        } else {
            files.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    files.sort();
    files
}
