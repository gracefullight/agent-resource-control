//! `arcctl sweep ...` (Phase 3 contract, wave 1): project roots (Lane A),
//! one immediate pass, the Activity history, the Docker status (Lane B) and
//! the usage-statistics status (Lane C), all over the daemon's `sweep.*`
//! and `telemetry.status` operations. The CLI never touches SQLite, the
//! filesystem under a root, Docker or the network itself. Rendering of each
//! lane's reply lives in that lane's file under `sweep/`.
//!
//! Headless Sweeper (contract): `sweep scan` and `sweep run --scan-only`
//! send `sweep.scan` (one request per kind, like `run`), `sweep inventory`
//! sends `sweep.inventory` and `sweep metrics` sends `sweep.metrics`. None
//! negotiates first and none falls back to `sweep.run`: a daemon that does
//! not serve the operation is reported as `SWEEP_UNSUPPORTED`. `--json`
//! prints the daemon's reply (one `{"kind", "result"}` line per scanned
//! kind); the text rendering lives in `sweep/scan.rs` (headless lane) and
//! `sweep/metrics.rs` (metrics lane).
use arc_ipc::{
    sweep::{
        self as wire,
        inventory::{self as inventory_wire, InventoryRequest, ScanRequest},
        project::RootsRequest,
        HistoryRequest, RunRequest, SweepKind,
    },
    Request, Response, PROTOCOL_VERSION,
};
use clap::{Args, Subcommand, ValueEnum};
use serde_json::{json, Value};
use std::{os::unix::net::UnixStream, path::Path, time::Duration};

mod cleanup_summary;
mod docker;
mod history;
mod metrics;
mod project;
mod scan;
mod telemetry;

/// A pass may take minutes on a large root; reads are short.
const RUN_TIMEOUT: Duration = Duration::from_secs(330);
const READ_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Subcommand)]
pub(crate) enum SweepCommand {
    /// Register, remove, pause, resume or list Project Sweep folders
    Roots {
        #[command(subcommand)]
        command: RootsCommand,
    },
    /// Run one sweep pass now instead of waiting for the 24-hour schedule
    Run(RunOptions),
    /// Find and record cleanup candidates now; deletes nothing
    Scan {
        /// Only this kind; every kind is scanned when omitted
        #[arg(long, value_enum)]
        kind: Option<Kind>,
        #[arg(long)]
        json: bool,
    },
    /// Show the candidates of the latest scan of each folder, Docker and agent-owned resources
    Inventory {
        #[arg(long, value_enum)]
        kind: Option<Kind>,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=200))]
        limit: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    /// Show Sweeper metrics, such as confirmed orphan terminations
    Metrics {
        #[arg(long)]
        json: bool,
    },
    /// Show recent sweep activity: candidates, protections and deletions
    History {
        #[arg(long, value_enum)]
        kind: Option<Kind>,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=200))]
        limit: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    /// Show whether Docker Sweep is available and why not
    Docker {
        #[command(subcommand)]
        command: DockerCommand,
    },
    /// Show the anonymous usage-statistics state and queue
    Telemetry {
        #[command(subcommand)]
        command: TelemetryCommand,
    },
    /// Show recorded cleanup summaries (Cleanup Summary Notifications)
    CleanupSummary {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum RootsCommand {
    /// Register a folder; prints the scope and permanent-deletion notice first
    Add {
        path: std::path::PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Stop sweeping a folder and forget it
    Remove {
        path: std::path::PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Keep a folder registered but skip it until resumed
    Pause {
        path: std::path::PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Sweep a paused folder again
    Resume {
        path: std::path::PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// List registered folders
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Args)]
pub(crate) struct RunOptions {
    /// Run immediately (required unless --scan-only; the daemon otherwise
    /// runs every 24 hours)
    #[arg(long, required_unless_present = "scan_only")]
    now: bool,
    /// Scan and record candidates only, like `arcctl sweep scan`
    #[arg(long)]
    scan_only: bool,
    /// Only this kind; every kind runs when omitted
    #[arg(long, value_enum)]
    kind: Option<Kind>,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Subcommand)]
pub(crate) enum DockerCommand {
    Status {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum TelemetryCommand {
    Status {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum Kind {
    Project,
    Docker,
    Worktree,
    Browser,
    Process,
    Conversation,
    Cache,
}
impl From<Kind> for SweepKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Project => Self::Project,
            Kind::Docker => Self::Docker,
            Kind::Worktree => Self::Worktree,
            Kind::Browser => Self::Browser,
            Kind::Process => Self::Process,
            Kind::Conversation => Self::Conversation,
            Kind::Cache => Self::Cache,
        }
    }
}

/// One request on its own owner-only connection. Errors keep the daemon's
/// code; an older daemon's `UNSUPPORTED_CAPABILITY` becomes
/// `SWEEP_UNSUPPORTED`.
pub(crate) fn exchange(
    socket: &Path,
    operation: &str,
    payload: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let unavailable = || crate::DAEMON_UNAVAILABLE.to_owned();
    let mut stream = UnixStream::connect(socket).map_err(|_| unavailable())?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|_| unavailable())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|_| unavailable())?;
    let mut request = Request::new(crate::request_id(), operation);
    request.payload = payload;
    let response: Response =
        arc_ipc::exchange(&mut stream, &request).map_err(|_| wire::ERROR_UNAVAILABLE.to_owned())?;
    if response.protocol_version != PROTOCOL_VERSION {
        return Err(crate::PROTOCOL_INCOMPATIBLE.into());
    }
    if response.request_id != request.request_id {
        return Err(crate::IPC_ERROR.into());
    }
    match (response.result, response.error) {
        (Some(value), None) if response.status == arc_ipc::STATUS_OK => Ok(value),
        (None, Some(error)) if error.code == arc_ipc::ERROR_UNSUPPORTED_CAPABILITY => {
            Err(wire::ERROR_UNSUPPORTED.into())
        }
        (None, Some(error)) if !error.code.is_empty() => Err(error.code),
        _ => Err(crate::IPC_ERROR.into()),
    }
}

fn print_json(value: &Value) {
    println!("{value}");
}

pub(crate) fn run(socket: &Path, command: SweepCommand) -> Result<(), String> {
    match command {
        SweepCommand::Roots { command } => {
            let (request, json_output) = match command {
                RootsCommand::List { json } => (RootsRequest::List {}, json),
                RootsCommand::Add { path, json } => (
                    RootsRequest::Add {
                        path: absolute(&path)?,
                    },
                    json,
                ),
                RootsCommand::Remove { path, json } => (
                    RootsRequest::Remove {
                        path: absolute(&path)?,
                    },
                    json,
                ),
                RootsCommand::Pause { path, json } => (
                    RootsRequest::Pause {
                        path: absolute(&path)?,
                    },
                    json,
                ),
                RootsCommand::Resume { path, json } => (
                    RootsRequest::Resume {
                        path: absolute(&path)?,
                    },
                    json,
                ),
            };
            project::roots(socket, request, json_output)
        }
        SweepCommand::Run(options) if options.scan_only => {
            scan_kinds(socket, options.kind, options.json)
        }
        SweepCommand::Scan { kind, json } => scan_kinds(socket, kind, json),
        SweepCommand::Inventory { kind, limit, json } => {
            let request = InventoryRequest {
                kind: kind.map(Into::into),
                limit,
            };
            let value = exchange(
                socket,
                wire::OPERATION_INVENTORY,
                json!(request),
                READ_TIMEOUT,
            )?;
            let result =
                inventory_wire::decode_inventory_result(&value, &request).map_err(str::to_owned)?;
            if json {
                print_json(&value);
            } else {
                scan::print_inventory(&result);
            }
            Ok(())
        }
        SweepCommand::Metrics { json } => {
            let value = exchange(socket, wire::OPERATION_METRICS, Value::Null, READ_TIMEOUT)?;
            let result = wire::metrics::decode_metrics_result(&value).map_err(str::to_owned)?;
            if json {
                print_json(&value);
            } else {
                metrics::print(&result);
            }
            Ok(())
        }
        SweepCommand::Run(options) => {
            let kinds = kinds(options.kind);
            for kind in kinds {
                let value = exchange(
                    socket,
                    wire::OPERATION_RUN,
                    json!(RunRequest { kind }),
                    RUN_TIMEOUT,
                )?;
                let result = wire::decode_run_result(&value).map_err(str::to_owned)?;
                if options.json {
                    print_json(&json!({"kind": kind, "result": result}));
                } else {
                    history::print_run(kind, &result);
                }
            }
            Ok(())
        }
        SweepCommand::History { kind, limit, json } => {
            let request = HistoryRequest {
                kind: kind.map(Into::into),
                limit,
            };
            let value = exchange(
                socket,
                wire::OPERATION_HISTORY,
                json!(request),
                READ_TIMEOUT,
            )?;
            let result = wire::decode_history_result(&value, &request).map_err(str::to_owned)?;
            if json {
                print_json(&value);
            } else {
                history::print(&result);
            }
            Ok(())
        }
        SweepCommand::Docker {
            command: DockerCommand::Status { json },
        } => {
            let value = exchange(
                socket,
                wire::OPERATION_DOCKER_STATUS,
                Value::Null,
                READ_TIMEOUT,
            )?;
            let status = wire::docker::decode_status(&value).map_err(str::to_owned)?;
            if json {
                print_json(&value);
            } else {
                docker::print(&status);
            }
            Ok(())
        }
        SweepCommand::Telemetry {
            command: TelemetryCommand::Status { json },
        } => {
            let value = exchange(
                socket,
                wire::OPERATION_TELEMETRY_STATUS,
                Value::Null,
                READ_TIMEOUT,
            )?;
            let status = wire::telemetry::decode_status(&value).map_err(str::to_owned)?;
            if json {
                print_json(&value);
            } else {
                telemetry::print(&status);
            }
            Ok(())
        }
        SweepCommand::CleanupSummary { json } => cleanup_summary::run(socket, json),
    }
}

fn kinds(kind: Option<Kind>) -> Vec<SweepKind> {
    match kind {
        Some(kind) => vec![kind.into()],
        None => SweepKind::ALL.to_vec(),
    }
}

/// `sweep.scan` for each selected kind, in order; the first error stops.
fn scan_kinds(socket: &Path, kind: Option<Kind>, json_output: bool) -> Result<(), String> {
    for kind in kinds(kind) {
        let request = ScanRequest { kind };
        let value = exchange(socket, wire::OPERATION_SCAN, json!(request), RUN_TIMEOUT)?;
        let result = inventory_wire::decode_scan_result(&value, &request).map_err(str::to_owned)?;
        if json_output {
            print_json(&json!({"kind": kind, "result": value}));
        } else {
            scan::print_scan(kind, &result);
        }
    }
    Ok(())
}

/// The lexical absolute form; the daemon canonicalizes and validates it.
fn absolute(path: &Path) -> Result<String, String> {
    std::path::absolute(path)
        .ok()
        .and_then(|path| path.into_os_string().into_string().ok())
        .ok_or_else(|| arc_ipc::ERROR_INVALID_REQUEST.to_owned())
}

pub(crate) const READ: Duration = READ_TIMEOUT;
