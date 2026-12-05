//! The one daemon of the safety suite: one temporary HOME, one real
//! resident daemon and the union of the configuration the safety
//! acceptances' own targets give it (`ARC_GIT_PATH`, the offline docker
//! stub, the loopback telemetry receiver, the sweep clock seam and the
//! start barrier). The project lab owns the daemon (inside the worktree
//! rig); the process and browser labs are views over it.
#[cfg(target_os = "macos")]
use crate::browser_lab;
use crate::{
    docker_support, lab, process_lab,
    receiver::Receiver,
    rig::{self, Rig},
    stub::{Engine, LOCAL},
    sweep_daemon::{SweepDaemon, View},
    telemetry,
};
use arc_ipc::{governor::GovernorSwitchKey, sweep::telemetry::TelemetryEvent};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// Start points released from the beginning. `worktree-delete` (AT-SWP-09)
/// and `docker-prune` stay held: the start-up Docker pass parks at its
/// prune until AT-SWP-21's queue is settled, so its `sweep_completed`
/// cannot join the three queued events.
const RELEASED: [&str; 7] = [
    "project",
    "docker-delete",
    "reaper-term",
    "reaper-kill",
    "browser-delete",
    "conversation-delete",
    "cache-delete",
];

pub struct Suite {
    /// The worktree rig over the project lab, which owns the daemon.
    pub rig: Rig,
    pub procs: View<process_lab::Lab>,
    #[cfg(target_os = "macos")]
    pub browsers: View<browser_lab::Lab>,
    pub engine: Engine,
    pub barrier: PathBuf,
    pub receiver: Receiver,
}

pub fn start() -> Suite {
    let receiver = Receiver::start(200);
    let prepared = SweepDaemon::prepare()
        .with_env("ARC_GIT_PATH", rig::GIT)
        .wire(&receiver)
        .with_env(telemetry::DIAGNOSTICS, "1");
    let engine = Engine::install(&prepared.bin);
    let root = prepared.fixture.root.clone();
    let barrier = root.join("barrier");
    fs::create_dir_all(&barrier).unwrap();
    for point in RELEASED {
        fs::write(barrier.join(format!("{point}.release")), b"").unwrap();
    }
    let clock = root.join("clock-shift");
    fs::write(&clock, "0").unwrap();
    let prepared = prepared
        .with_env("ARC_DOCKER_PATH", engine.executable.clone())
        .with_env("ARC_SWEEP_START_BARRIER", &barrier)
        .with_env("ARC_SWEEP_CLOCK_SHIFT_FILE", &clock);
    let rig = Rig::over(lab::Lab::from(prepared), Some(barrier.clone()));
    let procs = rig.lab.daemon.view(|daemon| process_lab::Lab {
        daemon,
        clock,
        ticks: root.join("ticks"),
    });
    // The browser lab's stubs on the shared PATH, as `browser_lab::Lab::with`
    // installs them; they are looked up only when a run starts.
    #[cfg(target_os = "macos")]
    let browsers = rig.lab.daemon.view(|daemon| {
        let stub = daemon.stub("chromium-stub", browser_lab::CHROMIUM_STUB);
        let personal_stub = daemon.stub("chrome-personal-stub", browser_lab::PERSONAL_STUB);
        fs::create_dir_all(daemon.home.join("agent")).unwrap();
        let home = fs::canonicalize(&daemon.home).unwrap();
        browser_lab::Lab {
            daemon,
            home,
            stub,
            personal_stub,
        }
    });
    Suite {
        rig,
        procs,
        #[cfg(target_os = "macos")]
        browsers,
        engine,
        barrier,
        receiver,
    }
}

impl Suite {
    pub fn daemon(&self) -> &SweepDaemon {
        &self.rig.lab.daemon
    }

    pub fn release(&self, point: &str) {
        fs::write(self.barrier.join(format!("{point}.release")), b"").unwrap();
    }

    /// AT-SWP-21 items 1-2 on this daemon: app_started is posted over TLS to
    /// the loopback receiver, three events queue while posts are refused,
    /// OFF on the switch route empties the queue and nothing is created or
    /// sent while OFF. Returns the request count at OFF.
    pub fn usage_statistics_off(&self) -> usize {
        let daemon = self.daemon();
        let initial = telemetry::status(daemon);
        assert_eq!(initial["enabled"], true, "{initial}");
        assert_eq!(initial["endpoint_configured"], true, "{initial}");
        let first = self.receiver.wait_requests(1);
        assert!(telemetry::events(&first, daemon)
            .iter()
            .any(|event| matches!(event, TelemetryEvent::AppStarted(_))));
        telemetry::wait_queued(daemon, "delivered events leave the queue", |n| n == 0);
        lab::wait("the start-up Docker pass parked at its prune", &mut || {
            self.barrier.join("docker-prune.reached").exists()
        });
        self.receiver.set_reply(503);
        for value in ["on", "off", "on"] {
            telemetry::set(daemon, "sweeper.dependency_dirs", value);
        }
        assert_eq!(telemetry::status(daemon)["queued_events"], 3);
        let at_off = self.receiver.requests().len();
        telemetry::set(daemon, "telemetry.enabled", "off");
        let off = telemetry::status(daemon);
        assert_eq!(
            (off["enabled"].clone(), off["queued_events"].clone()),
            (false.into(), 0.into()),
            "{off}"
        );
        // While OFF no event is created, not even by a finished pass.
        telemetry::set(daemon, "sweeper.shared_cache", "on");
        self.release("docker-prune");
        docker_support::wait_first_pass(daemon, &self.engine);
        assert_eq!(telemetry::status(daemon)["queued_events"], 0);
        assert_eq!(
            self.receiver.requests().len(),
            at_off,
            "no request while OFF"
        );
        at_off
    }

    /// Every `sweeper.*` switch reads back ON (scan-only OFF; the derived
    /// `sweeper.project_roots` follows the folders), except
    /// `sweeper.docker_named_volumes` unless `named_volumes`.
    pub fn assert_switches(&self, named_volumes: bool) {
        for key in GovernorSwitchKey::SWEEP {
            let name = key.as_str();
            if !name.starts_with("sweeper.") || key == GovernorSwitchKey::SweeperProjectRoots {
                continue;
            }
            let expected = match key {
                GovernorSwitchKey::SweeperScanOnly => false,
                GovernorSwitchKey::SweeperDockerNamedVolumes => named_volumes,
                _ => true,
            };
            let read = self.daemon().json(&["switch", "get", name]);
            assert_eq!(read["enabled"], expected, "{read}");
        }
    }

    /// AT-SWP-20 (remote context): with a remote context the Docker sweep
    /// is unavailable, deletes nothing and only the context is read.
    pub fn remote_docker_context_is_never_swept(&self) {
        self.engine.context("ssh://build01");
        let skip = self.engine.calls().len();
        let run = self
            .daemon()
            .json(&["sweep", "run", "--now", "--kind", "docker"]);
        assert_eq!(run["result"]["gate"], "docker unavailable", "{run}");
        assert_eq!(run["result"]["deleted"], 0, "{run}");
        let status = self.daemon().json(&["sweep", "docker", "status"]);
        assert_eq!(
            (status["available"].clone(), status["reason"].clone()),
            (false.into(), "remote_context".into()),
            "{status}"
        );
        let calls = self.engine.calls();
        assert!(
            calls[skip..]
                .iter()
                .all(|c| c.starts_with("context inspect")),
            "a remote engine is never contacted: {calls:?}"
        );
        self.engine.context(LOCAL);
    }

    /// `sweep run --now --json` of every kind: each kind's result.
    pub fn run_every_kind(&self) -> BTreeMap<String, Value> {
        let output = self.daemon().arcctl(&["sweep", "run", "--now", "--json"]);
        assert!(output.status.success(), "{output:?}");
        SweepDaemon::stdout(&output)
            .lines()
            .map(|line| {
                let value: Value = serde_json::from_str(line).unwrap();
                (
                    value["kind"].as_str().unwrap().to_owned(),
                    value["result"].clone(),
                )
            })
            .collect()
    }

    /// AT-SWP-21 item 3 and zero non-loopback sends: no event was queued or
    /// sent after OFF; every connection the daemon started was accepted by
    /// the loopback receiver (the only configured endpoint); and no received
    /// body names a fixture path, file or identity (`extra`).
    pub fn assert_nothing_sent_after_off(&self, at_off: usize, extra: &[String]) {
        let daemon = self.daemon();
        let status = telemetry::status(daemon);
        assert_eq!(
            (status["enabled"].clone(), status["queued_events"].clone()),
            (false.into(), 0.into()),
            "{status}"
        );
        let requests = self.receiver.requests();
        assert_eq!(requests.len(), at_off, "no request after OFF");
        assert_eq!(
            telemetry::counter(&status, "connects"),
            self.receiver.accepted() as u64,
            "every connection went to the loopback receiver: {status}"
        );
        telemetry::events_with(&requests, daemon, extra);
    }
}

/// Byte-for-byte snapshots of protected trees, taken before the passes.
#[derive(Default)]
pub struct Kept(Vec<Tree>);

/// One protected tree: its label, root, excluded subtree and files.
struct Tree {
    label: String,
    root: PathBuf,
    except: Option<PathBuf>,
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl Kept {
    pub fn add(&mut self, label: &str, root: &Path) {
        self.add_except(label, root, None);
    }

    /// A snapshot of `root` without the subtree `except`.
    pub fn add_except(&mut self, label: &str, root: &Path, except: Option<&Path>) {
        let except = except.map(Path::to_path_buf);
        let files = snapshot(root, except.as_deref());
        assert!(!files.is_empty(), "{label}: {}", root.display());
        self.0.push(Tree {
            label: label.to_owned(),
            root: root.to_path_buf(),
            except,
            files,
        });
    }

    pub fn assert_unchanged(&self) {
        for tree in &self.0 {
            assert!(
                snapshot(&tree.root, tree.except.as_deref()) == tree.files,
                "{} changed: {}",
                tree.label,
                tree.root.display()
            );
        }
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

fn snapshot(root: &Path, except: Option<&Path>) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = rig::snapshot(root);
    if let Some(except) = except {
        files.retain(|path, _| !path.starts_with(except));
    }
    files
}
