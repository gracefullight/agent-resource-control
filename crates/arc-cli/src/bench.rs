//! Proxy responsiveness (Phase 4 closeout; MET-029 item 1, G-04 item 1).
//!
//! `arcctl bench responsiveness --runs N [--json] -- <PROGRAM> [ARG...]`
//! runs the same workload N times in each arm with the proxy interactive
//! probe running throughout: OFF runs it directly, without ARC; ON runs it
//! through the user's path, built `arcctl exec` and the real daemon. It
//! never changes a stored switch. Per arm it reports completed count, exit
//! codes, wall time, CPU core-seconds, peak RSS and latency P50/P95 with the
//! sample count, labelled a proxy measurement with no improvement stated,
//! and records them through `meter.responsiveness.record`.
//!
//! `arcctl metrics responsiveness --run <ID> --arm off|on [--json]` reads
//! one stored run and arm through `meter.responsiveness`.
//!
//! Both need a daemon holding `arc_ipc::meter::responsiveness::ADVERTISEMENT`;
//! an older daemon gets a clear unsupported result naming the missing
//! operation, and no workload starts. Interval and sample count of the probe
//! are internal defaults (DEC-020); only the explicit configuration file
//! named by `ARC_BENCH_TUNING_FILE` changes them (`bench/tuning.rs`).
//! Both arms are measured from the same sources (`bench/workload.rs`): the
//! direct child's wait4 rusage gives CPU core-seconds and peak RSS, and the
//! Meter's `arc_platform::process_tree` reading of the same tree is reported
//! beside it as a cross-check. Latency P50/P95 are read back from the daemon.
//! The bench exits 0 when both arms ran and were recorded, whatever the
//! workload's own exit codes: every run's code is reported, never dropped.
use arc_ipc::meter::responsiveness::{valid_run_id, Arm, ResponsivenessQuery, MAX_RUNS};
use clap::{Args, Subcommand, ValueEnum};
use std::{
    ffi::OsString,
    path::Path,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

mod arm;
mod client;
mod probe;
mod report;
mod tuning;
mod workload;

#[derive(Debug, Subcommand)]
pub(crate) enum BenchCommand {
    /// Run a workload N times without and with ARC while a probe measures responsiveness (proxy measurement)
    #[command(
        override_usage = "arcctl bench responsiveness --runs <N> [--json] -- <PROGRAM> [ARG...]"
    )]
    Responsiveness(ResponsivenessArgs),
}

#[derive(Debug, Args)]
pub(crate) struct ResponsivenessArgs {
    /// Runs of the workload in each arm
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=MAX_RUNS as i64))]
    pub(crate) runs: u32,
    /// Emit the versioned JSON report
    #[arg(long)]
    pub(crate) json: bool,
    #[arg(required = true, num_args = 1.., last = true, value_name = "PROGRAM")]
    pub(crate) argv: Vec<OsString>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum MetricsCommand {
    /// Read the stored latency samples of one bench run and arm (count, P50, P95)
    Responsiveness {
        #[arg(long = "run", value_parser = parse_run_id)]
        run_id: String,
        #[arg(long, value_enum)]
        arm: ArmArg,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ArmArg {
    Off,
    On,
}

impl From<ArmArg> for Arm {
    fn from(arm: ArmArg) -> Self {
        match arm {
            ArmArg::Off => Arm::Off,
            ArmArg::On => Arm::On,
        }
    }
}

fn parse_run_id(value: &str) -> Result<String, String> {
    valid_run_id(value)
        .then(|| value.to_owned())
        .ok_or_else(|| "expected 1 to 64 lowercase letters, digits or '-'".to_owned())
}

/// `arcctl bench`.
pub(crate) fn run(command: BenchCommand) -> ExitCode {
    let BenchCommand::Responsiveness(args) = command;
    match responsiveness(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn responsiveness(args: ResponsivenessArgs) -> Result<(), String> {
    let socket = arc_core::socket_path().map_err(|_| client::UNAVAILABLE.to_owned())?;
    client::require(&socket, arc_ipc::meter::responsiveness::OPERATION_RECORD)?;
    let tuning = tuning::load()?;
    let run_id = run_id();
    let (program, rest) = args.argv.split_first().ok_or("INVALID_REQUEST")?;
    let mut arms = Vec::with_capacity(2);
    for arm in [Arm::Off, Arm::On] {
        let outcome = arm::run(arm, args.runs, program, rest, tuning)?;
        let batch = outcome.batch(&run_id, arm);
        let recorded = client::record(&socket, &batch)?;
        let query = ResponsivenessQuery {
            run_id: run_id.clone(),
            arm,
        };
        let latency = client::read(&socket, &query)?;
        arms.push(report::ArmReport::new(&outcome, &batch, recorded, latency));
    }
    let report = report::Report::new(&run_id, args.runs, tuning, arms);
    report::emit(&report, args.json)
}

/// `bench-<unix ms>-<pid>`: unique per bench on this host.
fn run_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    format!("bench-{millis}-{}", std::process::id())
}

/// `arcctl metrics`.
pub(crate) fn metrics(socket: &Path, command: MetricsCommand) -> Result<(), String> {
    let MetricsCommand::Responsiveness { run_id, arm, json } = command;
    client::require(socket, arc_ipc::meter::responsiveness::OPERATION_READ)?;
    let query = ResponsivenessQuery {
        run_id,
        arm: arm.into(),
    };
    let summary = client::read(socket, &query)?;
    report::emit_summary(&summary, json)
}
