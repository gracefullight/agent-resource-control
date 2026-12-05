//! Helpers shared by the Lane C targets (`sweep_telemetry`,
//! `sweep_telemetry_producers`, `sweep_telemetry_boundary`): a daemon wired
//! to the loopback receiver, status waits on observed state (60 s diagnostic
//! watchdogs, no timing sleeps) and the strict body check that scans every
//! received batch for identifying values.
#![allow(dead_code)] // Each target uses the subset it needs.
use crate::{
    receiver::{fixture, Receiver, Request},
    sweep_daemon::SweepDaemon,
};
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::telemetry::{decode_batch, SwitchChanged, TelemetryEvent, WireEvent, EVENTS_PATH},
};
use serde_json::Value;
use std::time::{Duration, Instant};

pub const ENDPOINT: &str = "ARC_TELEMETRY_ENDPOINT";
pub const CA_FILE: &str = "ARC_TELEMETRY_CA_FILE";
/// The retention-schedule seam: the cadence ticks every this many ms.
pub const INTERVAL: &str = "ARC_RETENTION_INTERVAL_MS";
/// The tick seam: the daemon appends `tick <n>` after each cadence tick.
pub const TICK_FILE: &str = "ARC_SWEEP_TICK_FILE";
/// Delivery counters in `telemetry status` (a test seam).
pub const DIAGNOSTICS: &str = "ARC_TELEMETRY_DIAGNOSTICS";
const WATCHDOG: Duration = Duration::from_secs(60);

/// A daemon that posts to `receiver` over TLS, trusting the fixture CA.
pub fn wired(receiver: &Receiver) -> SweepDaemon {
    SweepDaemon::prepare().wire(receiver)
}

impl SweepDaemon {
    pub fn wire(self, receiver: &Receiver) -> SweepDaemon {
        self.with_env(ENDPOINT, receiver.url())
            .with_env(CA_FILE, fixture("ca.pem"))
    }
    /// A fast cadence, a tick file and the delivery counters.
    pub fn observed(self) -> SweepDaemon {
        let ticks = self.fixture.root.join("ticks");
        self.with_env(INTERVAL, "50")
            .with_env(TICK_FILE, ticks)
            .with_env(DIAGNOSTICS, "1")
    }
    pub fn tick_file(&self) -> std::path::PathBuf {
        self.fixture.root.join("ticks")
    }
}

pub fn configured(receiver: &Receiver) -> SweepDaemon {
    wired(receiver).start()
}

pub fn status(daemon: &SweepDaemon) -> Value {
    daemon.json(&["sweep", "telemetry", "status"])
}

/// One delivery counter of `status` (needs the diagnostics seam).
pub fn counter(status: &Value, name: &str) -> u64 {
    status["diagnostics"][name]
        .as_u64()
        .unwrap_or_else(|| panic!("no diagnostics.{name} in {status}"))
}

/// Poll the daemon's own status until `done` holds (observed state).
pub fn wait_status(daemon: &SweepDaemon, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + WATCHDOG;
    loop {
        let current = status(daemon);
        if done(&current) {
            return current;
        }
        assert!(
            Instant::now() < deadline,
            "watchdog: {what}, status {current}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn wait_queued(daemon: &SweepDaemon, what: &str, done: impl Fn(u64) -> bool) -> u64 {
    let status = wait_status(daemon, what, |s| done(s["queued_events"].as_u64().unwrap()));
    status["queued_events"].as_u64().unwrap()
}

/// Wait until the daemon's cadence ticked `count` more times than it had
/// when this was called (the tick file is the daemon's own record).
pub fn wait_ticks(daemon: &SweepDaemon, count: usize) {
    let ticks = |daemon: &SweepDaemon| {
        std::fs::read_to_string(daemon.tick_file()).map_or(0, |text| text.lines().count())
    };
    let target = ticks(daemon) + count;
    let deadline = Instant::now() + WATCHDOG;
    while ticks(daemon) < target {
        assert!(Instant::now() < deadline, "watchdog: {count} more ticks");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn set(daemon: &SweepDaemon, key: &str, value: &str) {
    let output = daemon.arcctl(&["switch", "set", key, value]);
    assert!(output.status.success(), "{key} {value}: {output:?}");
}

pub fn switch(key: Key, enabled: bool) -> TelemetryEvent {
    TelemetryEvent::SwitchChanged(SwitchChanged { key, enabled })
}

/// Decode one post strictly (only the versioned set with typed properties)
/// and scan its raw text for every identifying value the fixture knows,
/// plus `extra` (project names, file names, hosts of the test's fixtures).
pub fn checked_with(
    request: &Request,
    daemon: &SweepDaemon,
    extra: &[String],
) -> Vec<(WireEvent, TelemetryEvent)> {
    let first_line = request.head.lines().next().unwrap();
    assert_eq!(first_line, format!("POST {EVENTS_PATH} HTTP/1.1"));
    let text = String::from_utf8(request.body.clone()).unwrap();
    let root = daemon.fixture.root.display().to_string();
    let pid = daemon.process.as_ref().map(|p| p.id().to_string());
    let mut forbidden = vec![
        root.clone(),
        daemon.home.display().to_string(),
        fixture("ca.pem").display().to_string(),
        // Path, file name, argv, environment and address fragments.
        "/Users/".into(),
        "/private/".into(),
        "/tmp".into(),
        "/var/".into(),
        "arc.sqlite3".into(),
        "arc.sock".into(),
        "ca.pem".into(),
        "--json".into(),
        "arcctl".into(),
        "HOME".into(),
        "PATH".into(),
        "ARC_".into(),
        "LLVM_PROFILE_FILE".into(),
        "127.0.0.1".into(),
        "localhost".into(),
    ];
    // A user name only ever appears as a whole value.
    for var in ["USER", "LOGNAME"] {
        if let Some(user) = std::env::var(var).ok().filter(|user| user.len() > 1) {
            forbidden.push(format!("\"{user}\""));
        }
    }
    forbidden.extend(extra.iter().cloned());
    if let Some(name) = std::path::Path::new(&root).file_name() {
        forbidden.push(name.to_string_lossy().into_owned());
    }
    for value in forbidden {
        assert!(!text.contains(&value), "{value:?} sent in {text}");
    }
    if let Some(pid) = pid {
        for pattern in [
            format!(":{pid},"),
            format!(":{pid}}}"),
            format!("\"{pid}\""),
        ] {
            assert!(!text.contains(&pattern), "PID sent in {text}");
        }
    }
    decode_batch(&request.body).unwrap_or_else(|error| panic!("{error}: {text}"))
}

pub fn checked(request: &Request, daemon: &SweepDaemon) -> Vec<(WireEvent, TelemetryEvent)> {
    checked_with(request, daemon, &[])
}

pub fn events(requests: &[Request], daemon: &SweepDaemon) -> Vec<TelemetryEvent> {
    events_with(requests, daemon, &[])
}

pub fn events_with(
    requests: &[Request],
    daemon: &SweepDaemon,
    extra: &[String],
) -> Vec<TelemetryEvent> {
    requests
        .iter()
        .flat_map(|request| checked_with(request, daemon, extra))
        .map(|(_, event)| event)
        .collect()
}

pub fn install_id(request: &Request, daemon: &SweepDaemon) -> String {
    let batch = checked(request, daemon);
    let id = batch[0].0.session_id.as_str().to_owned();
    assert!(batch.iter().all(|(wire, _)| wire.session_id.as_str() == id));
    id
}
