//! Shared production-daemon scenarios. Desktop supplies the actual registered Router callback.
//! Family modules alone own tool readiness, offline projects and private caches.
//! Each case below is a test of `arc-daemon` only: under the desktop crate's
//! `arc_desktop_suite_host` cfg the same items compile as plain helpers, so the
//! desktop binary runs just its registered-Router entrypoints and no shared
//! case twice.
pub mod cmake;
mod descriptors;
mod fixtures;
pub mod go;
mod scenarios;
pub mod seed_cache;
#[path = "../traffic_bun_scripts/mod.rs"]
pub mod shared;
pub mod swift;
pub mod timing;
mod witnesses;

pub use descriptors::{Form, Pair, NATIVE_FORMS, ORDERED_PAIRS};
pub use fixtures::{observer, settled, writable_cache};
pub use scenarios::{cargo_peer, pair};
use serde_json::{json, Value};
pub use shared::{
    binary, eventually, exchange, executable, log, root, sha, write, Case, Read, Run, RunnerTools,
};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
pub use witnesses::{
    entered, marker_ready, permit_history, queued, terminal, QueueWitness, ReadyWitness,
    ReleaseWitness,
};

/// The process-wide native prewarm barrier every scenario passes before it
/// takes the daemon fixture lock.
///
/// Cause of the host-speed failures of registered_go_ordered_pairs,
/// registered_go_execution_semantics and registered_cmake_ordered_pairs: a
/// scenario held the lock while other test threads were still compiling
/// SwiftPM seed trees and Swift direct baselines off-lock. On a saturated host
/// the spawned CLI's REGISTER/CLAIM/ENQUEUE round trips then outran its fixed
/// 1.8 s fail-open preparation budget, so it started the tool untracked. The
/// product budget is unchanged: no scenario starts until every family's seed
/// preparation (Go, CMake, both Swift pools) and the Swift baselines are done.
/// A failed family is reported by its own scenario, which repeats preparation.
pub fn prewarm_all() {
    static BARRIER: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    BARRIER.get_or_init(|| {
        let families: [fn(); 3] = [go::prewarm, cmake::prewarm, swift::prewarm_all];
        std::thread::scope(|scope| {
            for prewarm in families {
                scope.spawn(move || drop(std::panic::catch_unwind(prewarm)));
            }
        });
    });
}

fn finish_swift(run: &mut Run, code: i32) {
    run.release();
    let end = Instant::now() + Duration::from_secs(300);
    let status = loop {
        if let Some(status) = run.wrapper.child.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < end,
            "released Swift tool never exited: {}\n{}",
            log(&run.project.join("stdout")),
            log(&run.project.join("stderr"))
        );
        pause_between_observations();
    };
    assert_eq!(
        status.code(),
        Some(code),
        "{}\n{}",
        log(&run.project.join("stdout")),
        log(&run.project.join("stderr"))
    );
}

/// Pace a poll of observed state while a real native compiler runs.
///
/// A yield-only spin keeps one core busy (and, for SwiftPM, re-walks the plugin
/// tree that the compiler is writing) for the whole compile, so concurrent
/// cases starve the very builds they wait for. Success still comes only from
/// the observed state, and every caller keeps its own diagnostic watchdog.
pub(crate) fn pause_between_observations() {
    std::thread::sleep(Duration::from_millis(5));
}

/// A prepared real tool invocation, not a shell string or command language.
/// ready must witness an explicit native barrier; it cannot rely on elapsed time.
pub struct Prepared {
    pub form: Form,
    pub project: PathBuf,
    pub executable: PathBuf,
    pub argv: Vec<String>,
    pub ready: fn(&mut Run) -> bool,
    pub configure: fn(&Path, &mut Command),
}
impl Prepared {
    pub fn start<T: RunnerTools>(&self, case: &Case<T>, predecessor: Option<&str>) -> Run {
        let argv: Vec<_> = self.argv.iter().map(String::as_str).collect();
        Run::start_with(case, &self.project, &argv, |cmd| {
            (self.configure)(&self.project, cmd);
            if let Some(id) = predecessor {
                cmd.env("TBS_PREDECESSOR", id);
            }
        })
    }
}

/// Native diagnostics have their own negotiated vocabulary. Meter stays unchanged.
pub fn direct_read(socket: &Path, command: &str, args: Value) -> Value {
    let operation = match command {
        "traffic_job_diagnostics" => {
            assert_eq!(
                exchange(
                    socket,
                    arc_ipc::traffic::native::OPERATION_DIAGNOSTICS_CAPABILITIES,
                    Value::Null
                ),
                json!({"capability":arc_ipc::traffic::native::DIAGNOSTICS_CAPABILITY})
            );
            arc_ipc::traffic::native::OPERATION_DIAGNOSTICS_JOB
        }
        "meter_summary" => "meter.summary",
        _ => panic!("unsupported native-tools fixture read: {command}"),
    };
    exchange(socket, operation, args)
}

#[cfg(test)]
mod contract_tests {
    use super::*;
    #[cfg_attr(not(arc_desktop_suite_host), test)]
    fn shared_registration_is_exact_and_family_signatures_compile() {
        let semantics: [fn(Read); 3] = [go::semantics, swift::semantics, cmake::semantics];
        let pairs: [fn(Read); 3] = [go::pairs, swift::pairs, cmake::pairs];
        assert_eq!(semantics.len(), pairs.len());
        assert_eq!(NATIVE_FORMS.len(), 7);
        let mut ids = std::collections::BTreeSet::new();
        for pair in ORDERED_PAIRS {
            assert!(ids.insert(pair.id));
            assert_eq!(pair.first.class(), pair.second.class());
            assert_ne!(pair.first.is_native(), pair.second.is_native());
            assert_eq!(
                pair.id,
                format!("{}_then_{}", pair.first.id(), pair.second.id())
            );
        }
        assert_eq!(ids.len(), 14);
        for form in NATIVE_FORMS {
            assert_eq!(
                ORDERED_PAIRS
                    .iter()
                    .filter(|p| p.first == form || p.second == form)
                    .count(),
                2
            );
        }
    }
}
