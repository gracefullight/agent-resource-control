//! Fixture daemon and owned CLI children for the bounded Reaper journeys.
use super::{audit_rows, AuditRow};
use crate::{fixture, journey, native_exec, runtime};
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_ipc::{
    jobs::{JobId, JobSnapshot, Phase, StatusRequest, StatusResult, OPERATION_JOB_STATUS},
    Request,
};
use std::{
    fs,
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
pub(super) const ENDED: u64 = 20_000_000;
pub(super) const ELIGIBLE: u64 = ENDED + 600_000;

fn publish(path: &Path, value: u64) {
    let pending = path.with_extension("tmp");
    fs::write(&pending, value.to_string()).unwrap();
    fs::rename(pending, path).unwrap();
}

pub(super) struct Reaper {
    daemon: Option<runtime::OwnedChild>,
    pub(super) f: runtime::Fixture,
    pub(super) control: PathBuf,
    sequence: u64,
}

impl Reaper {
    pub(super) fn start() -> Self {
        let f = runtime::Fixture::with_binary(PathBuf::from(env!(
            "CARGO_BIN_EXE_arc-reaper-daemon-fixture"
        )));
        let control = f.root.join("reaper-control");
        fs::create_dir(&control).unwrap();
        publish(&control.join("clock"), 1_000);
        let mut reaper = Self {
            daemon: None,
            f,
            control,
            sequence: 0,
        };
        reaper.launch();
        reaper
    }

    fn launch(&mut self) {
        let mut command = self.f.isolated_command("test");
        command
            .env("ARC_REAPER", "process")
            .arg("--fixture-control")
            .arg(&self.control);
        let mut child = runtime::OwnedChild::new(command.spawn().unwrap());
        self.f
            .wait_for(&mut child, "Sweeper off. Process Reaper on.");
        self.daemon = Some(child);
    }

    pub(super) fn pass(&mut self, clock: u64) {
        publish(&self.control.join("clock"), clock);
        self.sequence += 1;
        publish(&self.control.join("pass"), self.sequence);
        journey::eventually("Reaper pass finished", || {
            fs::read_to_string(self.control.join("done"))
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                == Some(self.sequence)
        });
    }

    pub(super) fn restart(&mut self) {
        fixture::stop(&self.f, self.daemon.take().unwrap());
        fs::remove_file(self.control.join("pass")).unwrap();
        self.launch();
    }

    pub(super) fn stop(mut self) {
        fixture::stop(&self.f, self.daemon.take().unwrap());
    }
}

impl Drop for Reaper {
    fn drop(&mut self) {
        drop(self.daemon.take());
    }
}

fn status(f: &runtime::Fixture, query: StatusRequest) -> StatusResult {
    let mut request = Request::new("reaper-audit-status", OPERATION_JOB_STATUS);
    request.payload = serde_json::to_value(query).unwrap();
    let response = arc_ipc::exchange(&mut f.connect(), &request).unwrap();
    assert_eq!(response.status, "ok", "{response:?}");
    serde_json::from_value(response.result.unwrap()).unwrap()
}

pub(super) fn job(f: &runtime::Fixture, id: &JobId) -> JobSnapshot {
    let StatusResult::Found { job } = status(f, StatusRequest::ById { job_id: id.clone() }) else {
        panic!("missing job");
    };
    *job
}

/// Own the launcher and its descendants before starting the wrapper. The
/// lifetime channel also covers the interval before either PID is published.
pub(super) struct Managed {
    launcher: Option<runtime::OwnedChild>,
    pub(super) listener: Option<UnixListener>,
    pub(super) gate: Option<UnixStream>,
    wrapper_marker: PathBuf,
    child_marker: PathBuf,
    pub(super) wrapper: Option<ProcessIdentity>,
    pub(super) child: Option<ProcessIdentity>,
    job: Option<JobSnapshot>,
}

impl Managed {
    fn observe(&mut self) {
        fn marker(path: &Path) -> Option<ProcessIdentity> {
            let pid = fs::read_to_string(path).ok()?.trim().parse().ok()?;
            ProcessIdentity::capture(pid).ok()
        }
        if self.wrapper.is_none() {
            let launcher = self.launcher.as_ref().unwrap().child.id();
            self.wrapper = marker(&self.wrapper_marker).filter(|identity| {
                arc_platform::reaper_identity::capture(identity)
                    .is_ok_and(|process| process.parent_pid == launcher)
            });
        }
        if self.child.is_none() {
            if let Some(wrapper) = &self.wrapper {
                self.child = marker(&self.child_marker).filter(|identity| {
                    arc_platform::reaper_identity::capture(identity)
                        .is_ok_and(|process| process.parent_pid == wrapper.pid)
                });
            }
        }
    }

    pub(super) fn wait_for_identities(&mut self) {
        journey::eventually("owned wrapper and child identities", || {
            self.observe();
            self.wrapper.is_some() && self.child.is_some()
        });
    }

    pub(super) fn job(&self) -> &JobSnapshot {
        self.job.as_ref().unwrap()
    }
}

impl Drop for Managed {
    fn drop(&mut self) {
        drop(self.gate.take());
        drop(self.listener.take());
        if self.launcher.is_none() {
            return;
        }

        // The launcher publishes the wrapper PID immediately after spawn.
        // Keep it alive until that publication is observed, even on unwind.
        let deadline = Instant::now() + Duration::from_secs(60);
        while self.wrapper.is_none() && Instant::now() < deadline {
            self.observe();
            if self.wrapper.is_none() {
                thread::sleep(Duration::from_millis(5));
            }
        }
        if let Some(wrapper) = &self.wrapper {
            if probe_live(wrapper) == IdentityStatus::VerifiedMatch {
                // The wrapper forwards SIGTERM to its own child and waits it.
                unsafe { libc::kill(wrapper.pid as i32, libc::SIGTERM) };
            }
        }
        drop(self.launcher.as_mut().unwrap().child.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            self.observe();
            let live = [&self.child, &self.wrapper]
                .into_iter()
                .flatten()
                .any(|identity| probe_live(identity) == IdentityStatus::VerifiedMatch);
            if !live || Instant::now() >= deadline {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }

        // The shared owner kills any still-live identified descendants and
        // confirms their exit and lifetime-channel EOF, including on unwind.
        let mut launcher = self.launcher.take().unwrap();
        if let Some(child) = self.child.take() {
            launcher.own_process(child);
        }
        if let Some(wrapper) = self.wrapper.take() {
            launcher.own_process(wrapper);
        }
        drop(launcher);
    }
}

pub(super) fn spawn_managed(reaper: &Reaper, name: &str) -> Managed {
    let home = reaper.f.root.join(format!("home-{name}"));
    fs::create_dir(&home).unwrap();
    let control = reaper.f.root.join(format!("child-{name}.sock"));
    let listener = UnixListener::bind(&control).unwrap();
    let wrapper_marker = reaper.f.root.join(format!("wrapper-{name}.pid"));
    let child_marker = reaper.f.root.join(format!("child-{name}.pid"));
    let mut managed = Managed {
        launcher: None,
        listener: Some(listener),
        gate: None,
        wrapper_marker,
        child_marker,
        wrapper: None,
        child: None,
        job: None,
    };
    let mut command = Command::new("/bin/sh");
    command
        .env_clear()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("PATH", "/usr/bin:/bin")
        .env(arc_core::ARC_SOCKET_PATH, &reaper.f.socket)
        .env(arc_core::ARC_DB_PATH, &reaper.f.database)
        .env("ARC_FIXTURE_MODE", "echo")
        .env("ARC_FIXTURE_CONTROL", &control)
        .env("ARC_FIXTURE_MARKER", &managed.child_marker)
        .args([
            "-c",
            r#""$0" exec -- "$1" </dev/null >/dev/null 2>&1 & printf '%s\n' "$!" > "$2"; read _"#,
        ])
        .arg(journey::provisioned("arcctl"))
        .arg(journey::provisioned("arc-exec-fixture"))
        .arg(&managed.wrapper_marker)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    runtime::instrumentation::forward(&mut command);
    managed.launcher = Some(
        runtime::OwnedChild::spawn_with_descendants(
            command,
            reaper.f.root.join(format!("owners-{name}")),
        )
        .unwrap(),
    );
    managed
}

pub(super) fn orphanable(reaper: &Reaper, name: &str) -> Managed {
    let mut managed = spawn_managed(reaper, name);
    managed.wait_for_identities();
    let (gate, message) = native_exec::accept(managed.listener.as_ref().unwrap());
    managed.gate = Some(gate);
    let child: ProcessIdentity = serde_json::from_value(message["identity"].clone()).unwrap();
    assert_eq!(Some(&child), managed.child.as_ref());
    let mut found = None;
    journey::eventually("owned child registered", || {
        let StatusResult::Recent { jobs, .. } = status(&reaper.f, StatusRequest::Recent {}) else {
            return false;
        };
        found = jobs
            .into_iter()
            .filter(|summary| summary.phase == Phase::Running)
            .map(|summary| job(&reaper.f, &summary.job_id))
            .find(|job| job.child.as_ref() == Some(&child));
        found.is_some()
    });
    let job = found.unwrap();
    assert_eq!(Some(&job.observer), managed.wrapper.as_ref());
    assert_eq!(message["ppid"].as_u64(), Some(job.observer.pid as u64));
    journey::eventually("Reaper ownership registered", || {
        resource_state(&reaper.f, &job.job_id) == Some(("PROVEN".into(), "TRACKED".into()))
    });
    managed.job = Some(job);
    managed
}

pub(super) fn resource_state(f: &runtime::Fixture, id: &JobId) -> Option<(String, String)> {
    fixture::database(f)
        .query_row(
            "SELECT ownership_level,state FROM resource_objects WHERE resource_identity=?1",
            [id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .ok()
}

pub(super) fn rows(f: &runtime::Fixture, class: &str, id: &JobId) -> Vec<AuditRow> {
    audit_rows(f, class)
        .into_iter()
        .filter(|row| row.3 == id.as_str())
        .collect()
}

pub(super) fn all_reaper_rows(f: &runtime::Fixture) -> Vec<AuditRow> {
    fixture::database(f).prepare(
        "SELECT id,severity,event_type,entity_id,payload_redacted_json,created_at FROM audit_events WHERE event_type LIKE 'gc.%' OR event_type='reaper.decision' ORDER BY rowid"
    ).unwrap().query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)))
        .unwrap().map(Result::unwrap).collect()
}

pub(super) fn end_session(managed: &mut Managed) {
    let launcher = managed.launcher.as_mut().unwrap();
    drop(launcher.child.stdin.take());
    native_exec::wait(&mut launcher.child);
}
