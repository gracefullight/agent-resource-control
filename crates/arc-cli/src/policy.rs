//! `arcctl policy learning|windows|rollback` (Phase 4): the typed
//! learned-statistics and prediction-error read (Lane A, MET-028) and the
//! Adaptive Execution Window read (Lane B), and the learned policy version
//! rollback (Lane B, POL-012). Thresholds are never CLI inputs.
use clap::Subcommand;
use std::path::Path;

#[path = "policy/learning.rs"]
mod learning;
/// Phase 4 Lane B (task-2b): `arcctl policy rollback` (POL-012 item 2).
#[path = "policy/rollback.rs"]
mod rollback;
#[path = "policy/windows.rs"]
mod windows;

#[derive(Debug, Subcommand)]
pub(crate) enum PolicyCommand {
    /// Learned cost statistics per workload signature and per-job prediction error
    Learning {
        #[arg(long)]
        json: bool,
    },
    /// Adaptive Execution Windows per workload signature
    Windows {
        #[arg(long)]
        json: bool,
    },
    /// Restore the previous learned policy version (not the static L0 policy)
    Rollback {
        /// The newest active learned version, read first (0 when none)
        #[arg(long, value_name = "N")]
        expected_version: u64,
        #[arg(long)]
        json: bool,
    },
}

pub(crate) fn run(socket: &Path, command: PolicyCommand) -> Result<(), String> {
    match command {
        PolicyCommand::Learning { json } => learning::run(socket, json),
        PolicyCommand::Windows { json } => windows::run(socket, json),
        PolicyCommand::Rollback {
            expected_version,
            json,
        } => rollback::run(socket, expected_version, json),
    }
}
