//! Lane A rig: a real resident daemon (`plugins_daemon`), built `arcctl`,
//! the plugin-switch fixtures (`plugin_switch/fixture.rs`: the offline
//! `cargo` stub record, the vendor's shell, the project) and one holder job.
//!
//! The holder is `arcctl exec -- cargo build --arc-lane-a-hold`: the stub
//! marks it started and blocks reading a FIFO, so it is RUNNING with its
//! permit and holds the whole default Traffic budget (SRS 15.5 defaults:
//! Build reserves 2,000 of 2,000 CPU millis). While it holds, any queued
//! Build, Test or Lint job waits; a job that completes did not queue.
use super::fixture::{self, Ran, Stub};
use crate::{child_watchdog::Owned, coordination, plugin_switch, plugins_daemon::Daemon};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    ffi::CString,
    fs,
    io::Write,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

const HOLD_FLAG: &str = "--arc-lane-a-hold";
/// The three short-job classes, as the commands a vendor runs.
pub const CLASSES: [(&str, &str); 3] = [
    ("BUILD", "cargo build"),
    ("TEST", "cargo test"),
    ("LINT", "cargo clippy"),
];

pub struct Rig {
    pub daemon: Daemon,
    pub project: PathBuf,
    pub stub: Stub,
    _serial: coordination::Serial,
}

/// One job as the daemon recorded it.
#[derive(Debug, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    pub class: String,
    pub reason: String,
    pub uncertainty: String,
    pub outcome: String,
    pub permits: usize,
    pub queue_entries: usize,
    pub governor_mode: String,
    pub meter_rows: usize,
}

/// A background `arcctl exec`, killed with its process group on drop.
pub struct Background {
    pub owned: Owned,
    pub label: String,
}

impl Rig {
    pub fn start() -> Self {
        let serial = coordination::serial();
        let daemon = Daemon::start();
        let project = fixture::project(&daemon.fixture.root);
        let stub = Stub::install(&daemon);
        // The same recording stub, plus the hold branch.
        let root = &daemon.fixture.root;
        let quote = |name: &str| format!("'{}'", root.join(name).display());
        let script = format!(
            "#!/bin/sh\ncase \" $* \" in *\" {HOLD_FLAG} \"*) : > {held}; read _ < {fifo}; exit 3;; esac\nprintf '%s\\n' \"$*\" >> {starts}\npwd > {cwd}\n/usr/bin/env > {env}\nprintf 'stub-out\\n'\nprintf 'stub-err\\n' >&2\nexit 7\n",
            held = quote("held"),
            fifo = quote("hold.fifo"),
            starts = quote("cargo-starts"),
            cwd = quote("cargo-cwd"),
            env = quote("cargo-env"),
        );
        fs::write(root.join("bin/cargo"), script).unwrap();
        Self {
            daemon,
            project,
            stub,
            _serial: serial,
        }
    }

    pub fn root(&self) -> &Path {
        &self.daemon.fixture.root
    }

    /// Built `arcctl` in the project; asserts success.
    pub fn arcctl(&self, args: &[&str]) -> Vec<u8> {
        let mut command = self.daemon.arcctl(&self.project);
        command.args(args);
        let output = self
            .daemon
            .output(&mut command, &format!("arcctl {}", args.join(" ")));
        assert!(output.status.success(), "{args:?}: {output:?}");
        output.stdout
    }

    pub fn json(&self, args: &[&str]) -> Value {
        serde_json::from_slice(&self.arcctl(args)).unwrap()
    }

    /// `arcctl switch set <key> on|off --json`; returns the new revision.
    pub fn switch(&self, key: &str, on: bool) -> u64 {
        let value = if on { "on" } else { "off" };
        let reply = self.json(&["switch", "set", key, value, "--json"]);
        assert_eq!(
            (
                &reply["status"],
                &reply["changed"],
                &reply["switch"]["enabled"]
            ),
            (&json!("COMMITTED"), &json!(true), &json!(on)),
            "{key}: {reply}"
        );
        reply["switch"]["revision"].as_u64().unwrap()
    }

    /// `arcctl classify --json <command>` in the project.
    pub fn classify(&self, command: &str) -> (String, String) {
        let value = self.json(&["classify", "--json", command]);
        let field = |name: &str| value[name].as_str().unwrap().to_owned();
        (field("classification"), field("reason"))
    }

    /// The vendor runs `source` in the project: exactly one stub start.
    pub fn run(&self, source: &str) -> Ran {
        fixture::run_command(&self.daemon, &self.stub, &self.project, source)
    }

    /// `arcctl exec -- <command>` as the vendor's shell runs it.
    pub fn exec_source(&self, command: &str) -> String {
        format!("'{}' exec -- {command}", env!("CARGO_BIN_EXE_arcctl"))
    }

    /// `arcctl hook-exec -- <command>`, the route the hooks rewrite to.
    pub fn hook_exec_source(&self, command: &str) -> String {
        format!("'{}' hook-exec -- {command}", env!("CARGO_BIN_EXE_arcctl"))
    }

    /// The vendor's PreToolUse event for `command` in the project.
    pub fn event(&self, vendor: &str, command: &str) -> Value {
        let (_, _, _, _, text) = vendor_row(vendor);
        let mut event: Value = serde_json::from_str(text).unwrap();
        event["cwd"] = json!(self.project);
        event["tool_input"]["command"] = json!(command);
        if vendor == "codex" {
            event["tool_input"]["workdir"] = json!(self.project);
        }
        event
    }

    /// Run the vendor's installed PreToolUse hook on `command`.
    pub fn hook(&self, vendor: &str, command: &str, tag: &str) -> Output {
        let (_, settings, key, marker, _) = vendor_row(vendor);
        let recorded = plugin_switch::installed_command(&self.daemon.home, settings, key, marker);
        let input = self.root().join(format!("{vendor}-{tag}.json"));
        plugin_switch::run_hook(&self.daemon, &recorded, &self.event(vendor, command), input)
    }

    /// The vendor's tool call for `command` through its installed
    /// PreToolUse hook: the hook runs first and starts nothing itself; the
    /// vendor then runs, in its shell, the command the hook's response
    /// leaves it (its original `tool_input.command` for an empty
    /// pass-through response, else the response's updated input). Returns
    /// the hook's output and the one stub start of the whole call.
    pub fn tool_call(&self, vendor: &str, command: &str, tag: &str) -> (Output, Ran) {
        let starts = self.stub.count();
        let event = self.event(vendor, command);
        let output = self.hook(vendor, command, tag);
        assert_eq!(
            self.stub.count(),
            starts,
            "{vendor}: the hook itself starts nothing: {output:?}"
        );
        let original = event["tool_input"]["command"].as_str().unwrap().to_owned();
        let runs = if output.stdout.is_empty() {
            original
        } else {
            let response: Value = serde_json::from_slice(&output.stdout)
                .unwrap_or_else(|error| panic!("{vendor}: {error}: {output:?}"));
            plugin_switch::rewritten(vendor, &response)
                .unwrap_or_else(|| panic!("{vendor}: no command to run: {output:?}"))
        };
        let ran = self.run(&runs);
        assert_eq!(self.stub.count(), starts + 1, "{vendor}: {runs}");
        (output, ran)
    }

    /// The installed hook's managed rewrite of `command`.
    pub fn rewrite(&self, vendor: &str, command: &str, tag: &str) -> String {
        let output = self.hook(vendor, command, tag);
        assert_eq!(output.status.code(), Some(0), "{vendor}: {output:?}");
        let response: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{vendor}: {error}: {output:?}"));
        let managed = plugin_switch::rewritten(vendor, &response).expect("rewritten command");
        assert!(
            managed.contains(" hook-exec ") && managed.ends_with(&format!(" -- {command}")),
            "{vendor}: {managed}"
        );
        managed
    }

    /// Read-only `sqlite3` on the daemon's database.
    pub fn sql(&self, query: &str) -> String {
        let mut command = Command::new("/usr/bin/sqlite3");
        command.env_clear().env("HOME", &self.daemon.home).args([
            "-readonly",
            self.daemon.fixture.database.to_str().unwrap(),
            query,
        ]);
        let output = self.daemon.output(&mut command, "sqlite3 lane A");
        assert!(output.status.success(), "{query}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    pub fn job_ids(&self) -> BTreeSet<String> {
        self.sql("SELECT id FROM jobs")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn job(&self, id: &str) -> Job {
        let row = self.sql(&format!(
            "SELECT j.job_class, l.classification_reason, l.classification_uncertainty, \
             coalesce(l.outcome_kind,'-'), \
             (SELECT count(*) FROM permits p WHERE p.job_id=j.id), \
             (SELECT count(*) FROM traffic_entries t WHERE t.job_id=j.id), \
             coalesce((SELECT mode FROM governor_jobs g WHERE g.job_id=j.id),'-'), \
             (SELECT count(*) FROM job_meter_summaries m WHERE m.job_id=j.id) \
             FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id WHERE j.id='{id}'"
        ));
        let fields: Vec<&str> = row.split('|').collect();
        assert_eq!(fields.len(), 8, "{id}: {row}");
        Job {
            id: id.to_owned(),
            class: fields[0].to_owned(),
            reason: fields[1].to_owned(),
            uncertainty: fields[2].to_owned(),
            outcome: fields[3].to_owned(),
            permits: fields[4].parse().unwrap(),
            queue_entries: fields[5].parse().unwrap(),
            governor_mode: fields[6].to_owned(),
            meter_rows: fields[7].parse().unwrap(),
        }
    }

    /// Run `source` and return what ran and the one job it recorded.
    pub fn run_recorded(&self, source: &str) -> (Ran, Job) {
        let before = self.job_ids();
        let ran = self.run(source);
        let new: Vec<String> = self.job_ids().difference(&before).cloned().collect();
        assert_eq!(new.len(), 1, "{source}: {new:?}");
        (ran, self.job(&new[0]))
    }

    /// Wait on observed state: until `ready` holds, within the watchdog.
    pub fn until<T>(&self, label: &str, mut ready: impl FnMut() -> Option<T>) -> T {
        let started = Instant::now();
        loop {
            if let Some(value) = ready() {
                return value;
            }
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "{label}: not observed before the 60 s watchdog"
            );
            std::thread::yield_now();
        }
    }

    /// `arcctl exec -- <command>` in the background, its streams in files.
    pub fn background(&self, command: &str, label: &str) -> Background {
        let mut process = self.daemon.arcctl(&self.project);
        process.arg("exec").arg("--");
        process.args(command.split(' '));
        let log = |stream: &str| {
            Stdio::from(fs::File::create(self.root().join(format!("{label}.{stream}"))).unwrap())
        };
        process
            .stdin(Stdio::null())
            .stdout(log("out"))
            .stderr(log("err"));
        Background {
            owned: Owned::spawn(&mut process).unwrap(),
            label: label.to_owned(),
        }
    }

    /// The id a background `arcctl exec` names in its QUEUED notice, read
    /// from its stderr file (no database polling), whose queue entry is then
    /// QUEUED.
    pub fn queued(&self, job: &Background) -> String {
        let err = self.root().join(format!("{}.err", job.label));
        let id = self.until(&format!("{}: QUEUED notice", job.label), || {
            let text = fs::read_to_string(&err).ok()?;
            let id = text.split("Reference: ").nth(1)?.lines().next()?;
            (text.starts_with("QUEUED\n") && text.ends_with('\n')).then(|| id.to_owned())
        });
        let state = self.sql(&format!(
            "SELECT state FROM traffic_entries WHERE job_id='{id}'"
        ));
        assert_eq!(state, "QUEUED", "{}: {id}", job.label);
        id
    }

    /// The id of the one job recorded since `before` whose queue entry is
    /// in `state`.
    pub fn new_job_in(&self, before: &BTreeSet<String>, state: &str, label: &str) -> String {
        // One read-only query per observation.
        let query = format!("SELECT job_id FROM traffic_entries WHERE state='{state}'");
        self.until(label, || {
            self.sql(&query)
                .lines()
                .find(|id| !before.contains(*id))
                .map(str::to_owned)
        })
    }

    /// Start the holder and return it with its job id once RUNNING with an
    /// ACTIVE permit.
    pub fn hold(&self) -> (Background, String) {
        let fifo = CString::new(self.root().join("hold.fifo").as_os_str().as_bytes()).unwrap();
        let _ = fs::remove_file(self.root().join("hold.fifo"));
        let _ = fs::remove_file(self.root().join("held"));
        // SAFETY: a valid NUL-terminated path; mkfifo has no other inputs.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        let before = self.job_ids();
        let holder = self.background(&format!("cargo build {HOLD_FLAG}"), "holder");
        // The stub's mark first (a stat per observation), then its entry.
        self.until("holder stub started", || {
            self.root().join("held").exists().then_some(())
        });
        let id = self.new_job_in(&before, "RUNNING", "holder running");
        assert_eq!(self.permit(&id), "ACTIVE");
        (holder, id)
    }

    /// The holder's permit state.
    pub fn permit(&self, id: &str) -> String {
        self.sql(&format!("SELECT state FROM permits WHERE job_id='{id}'"))
    }

    /// Release the holder: it exits with its own status 3, never a signal.
    pub fn release(&self, mut holder: Background, id: &str) {
        assert!(
            holder.owned.child.try_wait().unwrap().is_none(),
            "the holder was still running"
        );
        let mut fifo = fs::OpenOptions::new()
            .write(true)
            .open(self.root().join("hold.fifo"))
            .unwrap();
        fifo.write_all(b"go\n").unwrap();
        drop(fifo);
        let status = holder.owned.wait(&holder.label).unwrap();
        assert_eq!(status.code(), Some(3), "{status:?}");
        let job = self.until("holder recorded", || {
            let job = self.job(id);
            (job.outcome != "-").then_some(job)
        });
        assert_eq!(job.outcome, "EXITED", "{job:?}");
    }

    /// Wait for a background job's own exit status.
    pub fn finish(&self, mut job: Background) -> Option<i32> {
        job.owned.wait(&job.label).unwrap().code()
    }

    /// The number of `policy.changed` rows for `key`.
    pub fn changes(&self, key: &str) -> usize {
        self.sql(&format!(
            "SELECT count(*) FROM audit_events WHERE event_type='policy.changed' AND entity_id='{key}'"
        ))
        .parse()
        .unwrap()
    }
}

fn vendor_row(
    vendor: &str,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    *plugin_switch::VENDORS
        .iter()
        .find(|row| row.0 == vendor)
        .unwrap()
}
