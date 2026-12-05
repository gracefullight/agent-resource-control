//! Start a daemon with the stub and wait on observed state.
use crate::{
    stub::{Engine, PRUNE_CALL},
    sweep_daemon::SweepDaemon,
};
use serde_json::Value;
use std::time::{Duration, Instant};

pub fn start() -> (SweepDaemon, Engine) {
    let prepared = SweepDaemon::prepare();
    let engine = Engine::install(&prepared.bin);
    let daemon = prepared
        .with_env("ARC_DOCKER_PATH", engine.executable.clone())
        .start();
    (daemon, engine)
}

/// Poll `arcctl <args> --json` until `done` holds (60 s watchdog).
pub fn wait_for(daemon: &SweepDaemon, args: &[&str], done: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let value = daemon.json(args);
        if done(&value) {
            return value;
        }
        assert!(Instant::now() < end, "watchdog: arcctl {args:?}: {value}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn history(daemon: &SweepDaemon) -> Vec<Value> {
    daemon.json(&["sweep", "history", "--kind", "docker", "--limit", "200"])["entries"]
        .as_array()
        .unwrap()
        .clone()
}

pub fn entry(entries: &[Value], masked: &str) -> Value {
    entries
        .iter()
        .find(|e| e["masked_path"] == masked)
        .unwrap_or_else(|| panic!("{masked} not in {entries:?}"))
        .clone()
}

/// The pass the daemon runs at start (first retention tick) has finished:
/// its last step, the BuildKit prune, is VERIFIED.
pub fn wait_first_pass(daemon: &SweepDaemon, engine: &Engine) {
    wait_for(daemon, &["sweep", "history", "--kind", "docker"], |h| {
        h["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["catalogue_class"] == "docker build cache" && e["state"] == "VERIFIED")
    });
    assert_eq!(engine.destructive_calls(), [PRUNE_CALL], "empty engine");
    engine.assert_no_unexpected_calls();
}

/// Destructive calls after the first `skip`, sorted.
pub fn destructive_since(engine: &Engine, skip: usize) -> Vec<String> {
    let mut calls: Vec<String> = engine.destructive_calls().into_iter().skip(skip).collect();
    calls.sort();
    engine.assert_no_unexpected_calls();
    calls
}

pub fn sorted(list: &[String]) -> Vec<String> {
    let mut list = list.to_vec();
    list.sort();
    list
}
