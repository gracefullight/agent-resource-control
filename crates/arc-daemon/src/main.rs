//! Resident ARC daemon: migrate, then serve owner-only local IPC until SIGTERM.
//!
//! The single SQLite writer stays inside this process. The full Sweeper does
//! not start. The bounded process Reaper (`reaper.rs`) runs only when
//! `ARC_REAPER=process` is set; it then records its decisions in
//! `gc_operations` and `audit_events`, and only a managed-exec wrapper ever
//! signals its own child.

mod accept_recovery;
mod admission;
mod connection;
mod db_worker;
mod instance;
mod job_meter_dispatch;
mod lifecycle;
mod limits;
mod meter;
mod platform;
mod reaper;
mod runtime_metrics;
mod runtime_report;
mod server;
mod sweep;
mod switch_effects;
mod transport;

#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod meter_policy_tests;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../tests/support/native_fixture.rs"]
mod native_fixture;
#[cfg(test)]
#[allow(dead_code)] // The standalone transport target uses the remaining test helpers.
mod transport_test_support;

mod entry;
#[cfg(test)]
use entry::prepare_instance;

fn main() -> std::process::ExitCode {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("Failed building the Runtime");
    let code = runtime.block_on(serve());
    // The resident shutdown above already ran within its own deadline. A
    // cadence Sweeper walk on the blocking pool runs at Darwin background
    // priority (`sweep::project::priority`), which a saturated host can
    // starve indefinitely; dropping the runtime waited for it, so SIGTERM
    // left the process running (observed past a 60 s watchdog). Its work is
    // the same as at a crash, which the GC ledger already recovers, so wait
    // at most one shutdown budget for blocking work, then exit.
    runtime.shutdown_timeout(limits::RuntimeLimits::default().shutdown_timeout);
    code
}

async fn serve() -> std::process::ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some("--build-identity".as_ref()) {
        println!("{}", env!("ARC_DAEMON_BUILD_IDENTITY"));
        return std::process::ExitCode::SUCCESS;
    }
    entry::run(None).await
}
