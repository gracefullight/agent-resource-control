//! `arcctl policy learning|windows` (Phase 4 contract, wave 1): the typed
//! learned-statistics and prediction-error read (Lane A, MET-028) and the
//! Adaptive Execution Window read (Lane B). Thresholds are never CLI inputs.
use clap::Subcommand;
use std::path::Path;

#[path = "policy/learning.rs"]
mod learning;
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
}

pub(crate) fn run(socket: &Path, command: PolicyCommand) -> Result<(), String> {
    match command {
        PolicyCommand::Learning { json } => learning::run(socket, json),
        PolicyCommand::Windows { json } => windows::run(socket, json),
    }
}
