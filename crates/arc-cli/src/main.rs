//! `arcctl`: diagnostics and literal command classification over owner-only IPC.
//!
//! It dials the owner-only Unix socket and never opens SQLite itself.

mod bench;
mod capability;
mod classify;
mod client_role;
mod doctor;
mod event_digest;
mod exec;
mod governor;
mod hooks;
mod job;
mod launcher;
mod meter;
mod plugins;
mod policy;
mod release;
mod setup;
mod status_report;
mod sweep;
mod switch;

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native_fixture;

use arc_ipc::{self, Request, Response, OPERATION_DOCTOR, PROTOCOL_VERSION};
use clap::{Parser, Subcommand};
use std::{
    os::unix::net::UnixStream,
    process::ExitCode,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DAEMON_UNAVAILABLE: &str = "DAEMON_UNAVAILABLE";
const PROTOCOL_INCOMPATIBLE: &str = "PROTOCOL_INCOMPATIBLE";
const INTEGRITY_FAILED: &str = "INTEGRITY_FAILED";
const IPC_ERROR: &str = "IPC_ERROR";
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Parser)]
#[command(
    name = "arcctl",
    version,
    about = "Inspect the resident ARC daemon. Stop it with SIGTERM.",
    color = clap::ColorChoice::Never,
    arg_required_else_help = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Control the durable Governor switch
    Daemon {
        #[command(subcommand)]
        command: governor::DaemonCommand,
    },
    /// Inspect host resources, daemon overhead or one persisted job summary
    Meter {
        #[command(subcommand)]
        command: meter::MeterCommand,
    },
    /// Inspect the vendor plugin catalogue the daemon detects
    Plugins {
        #[command(subcommand)]
        command: plugins::PluginsCommand,
    },
    /// Project, Docker and usage-statistics sweeps (Phase 3)
    Sweep {
        #[command(subcommand)]
        command: sweep::SweepCommand,
    },
    /// Read or change a sweep or usage-statistics switch
    Switch {
        #[command(subcommand)]
        command: switch::SwitchCommand,
    },
    /// Read learned cost statistics and Adaptive Execution Windows (Phase 4)
    Policy {
        #[command(subcommand)]
        command: policy::PolicyCommand,
    },
    /// Proxy measurements of a workload without and with ARC (Phase 4)
    Bench {
        #[command(subcommand)]
        command: bench::BenchCommand,
    },
    /// Read stored proxy measurements (Phase 4)
    Metrics {
        #[command(subcommand)]
        command: bench::MetricsCommand,
    },
    /// Install or completely uninstall ARC for this account (Phase 5)
    Setup {
        #[command(subcommand)]
        command: setup::SetupCommand,
    },
    /// Write or verify a release manifest (Phase 5)
    Release {
        #[command(subcommand)]
        command: release::ReleaseCommand,
    },
    /// Run a program and its arguments directly.
    #[command(override_usage = "arcctl exec -- <PROGRAM> [ARG...]")]
    #[command(long_about = "Run a program and its arguments directly.
Fallback applies to tracking outages. Invalid protocol replies and local preparation failures stop execution before a child starts.")]
    #[command(after_help = "Examples:
  arcctl exec -- cargo test
  arcctl exec -- bun test
  arcctl exec -- pytest tests/test_native.py::test_one -q
  arcctl exec -- .venv/bin/python -m pytest -k 'fast or smoke'
  arcctl exec -- python -m unittest discover -s tests
  arcctl exec -- go build -p 2 ./...
  arcctl exec -- go test -run TestSmoke ./...
  arcctl exec -- go vet ./...
  arcctl exec -- swift build --package-path ./Package -c release -j 2
  arcctl exec -- swift test --package-path ./Package --filter Smoke
  arcctl exec -- cmake --build ./build --config Debug -j 2
  arcctl exec -- ctest --test-dir ./build --output-on-failure
  arcctl exec -- printf '%s\\n' 'two words'
  arcctl exec -- '/path/with spaces/tool' '' '--help' '|'

Your shell handles quoting before ARC receives arguments.
ARC does not interpret pipes, redirections, substitutions or shell operators.
If the daemon is unavailable or tracking is unconfirmed due to an outage or exhausted DB_BUSY retries, ARC still attempts the command once.
Each admission exchange has a bounded outage budget; a healthy queued job waits for a permit.
Direct local cargo build, cargo test, cargo clippy, cargo fmt and one-shot bun test jobs use the default Traffic windows and resource reservations when the daemon supports them. Supported pytest, python -m pytest and python -m unittest forms share the TEST window through a negotiated capability. Virtual-environment executable paths are recognized lexically; ARC preserves the chosen executable and arguments. See docs/managed-exec.md for the finite selector/option grammar. Bun watch, hot and unresolved forms bypass scheduling.
Cancellation, invalid arguments, invalid protocol replies, local preparation failures and explicit authenticated rejection do not start a child.
On macOS, bounded go build, swift build and cmake --build forms share BUILD; go test, swift test and ctest share TEST; go vet shares LINT. Native tools negotiate traffic.native-tools within protocol 1. Bare names and explicit native executable paths are recognized lexically without running tools or project code. Unsupported flags, wrappers, unresolved targets and script/dashboard modes bypass admission and execute the original command once; examples include go test -exec custom ./..., swift test --list-tests, cmake --build build --target custom and ctest -S dashboard.cmake. See the paired supported/bypass examples in docs/managed-exec.md.
Tracking diagnostics go to stderr; the child keeps its native streams, exit status and terminal behavior.
Stopping the daemon does not stop the running child.
Use arcctl job status to list last-known lifecycle records.
Use arcctl job status <JOB_ID> to observe a record after daemon recovery; this may update the lifecycle record.
Use arcctl meter summary --job <JOB_ID> --json for persisted CPU used, run elapsed, queue wait and accounting quality.
A reference does not confirm a saved record. A missing record does not show whether the command ran.
Daemon recovery never replays the command. Do not launch another copy to recover tracking.
Desktop integration, native Windows acceptance, vendor hooks and other scheduling policies remain outstanding.")]
    Exec {
        #[arg(required = true, num_args = 1.., last = true, value_name = "PROGRAM")]
        argv: Vec<std::ffi::OsString>,
    },
    /// Launch a vendor's agent CLI as a process tree ARC manages
    #[command(override_usage = launcher::USAGE, after_help = launcher::AFTER_HELP)]
    Launch(launcher::LaunchArgs),
    /// Manage the bounded agent hook integrations
    Hooks {
        #[command(subcommand)]
        command: hooks::HooksCommand,
    },
    /// Internal execution route used by the agent hook adapters
    #[command(hide = true)]
    HookExec {
        /// Vendor hook event this run delivers; consumed by arcctl, never by the child
        #[arg(long = "arc-event", value_name = "KEY", hide = true)]
        event: Option<String>,
        /// Vendor adapter that rewrote this run; consumed by arcctl, never by the child
        #[arg(long = "arc-vendor", value_name = "ID", hide = true)]
        vendor: Option<String>,
        /// The hook process's own measured time; consumed by arcctl, never by the child
        #[arg(long = "arc-hook-overhead-ms", value_name = "MS", hide = true)]
        hook_overhead_ms: Option<String>,
        /// The hook's opaque session digest; consumed by arcctl, never by the child
        #[arg(long = "arc-session", value_name = "DIGEST", hide = true)]
        session: Option<String>,
        /// The conversation record path the hook observed; consumed by arcctl, never by the child
        #[arg(long = "arc-record", value_name = "PATH", hide = true)]
        record: Option<std::ffi::OsString>,
        /// Request whose stage this is; consumed by arcctl, never by the child
        #[arg(long = "arc-request", value_name = "ID")]
        request: Option<String>,
        #[arg(required = true, num_args = 1.., last = true, value_name = "PROGRAM")]
        argv: Vec<std::ffi::OsString>,
    },
    /// Inspect persistent lifecycle records without launching work
    Job {
        #[command(subcommand)]
        command: JobCommand,
    },
    /// Report daemon liveness and protocol
    Status {
        /// Add the least-privilege and resource-control sections as JSON
        #[arg(long)]
        json: bool,
    },
    /// Check database integrity and schema compatibility through the daemon
    #[command(
        after_help = "If the daemon failed before startup, inspect its stderr for the cause."
    )]
    Doctor,
    /// Analyze literal command text without executing it
    #[command(
        after_help = "Pass the entire command as one quoted argument. In POSIX shells, single quotes preserve literal text. Your shell processes quoting and substitutions before ARC receives input. Command text is analyzed, not executed.

Examples:
  arcctl classify 'cargo test'
  arcctl classify --json 'gh workflow run ci.yml'
  arcctl classify 'cargo test && gh workflow run ci.yml'
  arcctl classify 'cargo test -- \"gh workflow run ci.yml\"'
  arcctl classify --shell bash -- 'cargo test'
  arcctl classify -- ''
  arcctl classify --shell powershell -- 'cargo test'"
    )]
    Classify {
        /// Shell syntax subset (sh, bash, zsh); other values return UNKNOWN
        #[arg(long)]
        shell: Option<String>,
        /// Emit only the typed four-field JSON result
        #[arg(long)]
        json: bool,
        /// With --json, add the workspace analysis: cache hit or miss and per-member classes
        #[arg(long, requires = "json")]
        diagnostics: bool,
        /// Entire command as one literal UTF-8 argument
        command: String,
    },
}

#[derive(Debug, Subcommand)]
enum JobCommand {
    /// Show one job or the 50 most recent last-known records
    Status { job_id: Option<String> },
    /// Read negotiated, last-recorded classification and admission facts
    Diagnostics {
        job_id: String,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            use clap::error::ErrorKind;
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp
                    | ErrorKind::DisplayVersion
                    | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            ) {
                let success = !error.use_stderr();
                let _ = error.print();
                return if success {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                };
            }
            if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("exec")) {
                return exec::invalid();
            }
            if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("job")) {
                return job::invalid();
            }
            if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("meter")) {
                return meter::invalid();
            }
            // Preserve legacy usage errors outside the new classification command.
            if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("classify")) {
                error.exit();
            }
            // Clap's default unknown-argument errors echo the supplied value.
            eprintln!(
                "INVALID_REQUEST\nPass exactly one command string. Use arcctl classify --help."
            );
            return ExitCode::from(2);
        }
    };
    client_role::declare(client_role::of(&cli.command));
    let command = match cli.command {
        Command::Exec { argv } => return exec::run(argv),
        Command::Launch(args) => return launcher::run(args),
        Command::HookExec {
            event,
            vendor,
            hook_overhead_ms,
            session,
            record,
            request,
            argv,
        } => {
            return exec::run_hook(
                argv,
                request,
                event,
                (vendor, hook_overhead_ms, session),
                record,
            )
        }
        Command::Hooks { command } => return hooks::run(command),
        Command::Plugins { command } => return plugins::run(command),
        Command::Bench { command } => return bench::run(command),
        Command::Setup { command } => return setup::run(command),
        Command::Release { command } => return release::run(command),
        Command::Job {
            command: JobCommand::Status { job_id },
        } => return job::run(job_id),
        Command::Job {
            command: JobCommand::Diagnostics { job_id, json },
        } => return job::diagnostics::run(job_id, json),
        command => command,
    };
    let classification = matches!(&command, Command::Classify { .. });
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => {
            eprintln!("{code}");
            if classification {
                eprintln!("{}", classify::recovery(&code));
            }
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> Result<(), String> {
    let socket = arc_core::socket_path().map_err(|_| DAEMON_UNAVAILABLE)?;
    match command {
        Command::Exec { .. }
        | Command::Launch(_)
        | Command::HookExec { .. }
        | Command::Hooks { .. }
        | Command::Plugins { .. }
        | Command::Bench { .. }
        | Command::Setup { .. }
        | Command::Release { .. }
        | Command::Job { .. } => unreachable!("handled before diagnostics"),
        Command::Daemon { command } => governor::run(&socket, command),
        Command::Sweep { command } => sweep::run(&socket, command),
        Command::Switch { command } => switch::run(&socket, command),
        Command::Policy { command } => policy::run(&socket, command),
        Command::Metrics { command } => bench::metrics(&socket, command),
        Command::Status { json } => status_report::run(&socket, json),
        Command::Meter { command } => meter::dispatch(&socket, command),
        Command::Doctor => doctor::run(&socket),
        Command::Classify {
            command,
            shell,
            json,
            diagnostics,
        } => classify::run(&socket, command, shell, json, diagnostics).map_err(str::to_owned),
    }
}

fn request(socket: &std::path::Path, operation: &str) -> Result<Response, &'static str> {
    let mut stream = UnixStream::connect(socket).map_err(|_| DAEMON_UNAVAILABLE)?;
    stream
        .set_read_timeout(Some(TIMEOUT))
        .map_err(|_| DAEMON_UNAVAILABLE)?;
    stream
        .set_write_timeout(Some(TIMEOUT))
        .map_err(|_| DAEMON_UNAVAILABLE)?;

    let request = Request::new(request_id(), operation);
    let response = arc_ipc::exchange(&mut stream, &request).map_err(|_| DAEMON_UNAVAILABLE)?;
    if response.protocol_version != PROTOCOL_VERSION {
        return Err(PROTOCOL_INCOMPATIBLE);
    }
    if response.request_id != request.request_id {
        return Err(IPC_ERROR);
    }
    if operation == OPERATION_DOCTOR {
        return Ok(response);
    }
    if let Some(error) = &response.error {
        return Err(match error.code.as_str() {
            arc_ipc::ERROR_PROTOCOL_INCOMPATIBLE => PROTOCOL_INCOMPATIBLE,
            arc_ipc::ERROR_INTEGRITY_FAILED => INTEGRITY_FAILED,
            _ => IPC_ERROR,
        });
    }
    Ok(response)
}

fn request_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!("arcctl-{}-{nanos}", std::process::id())
}
