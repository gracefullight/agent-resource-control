//! Explicit single-run comparisons. Only digests of inputs are persisted.
#[path = "savings/revision.rs"]
mod revision;
#[path = "savings/supervise.rs"]
mod supervise;
use arc_ipc::{
    client::{advertisement, exchange_until, Continuity, ExchangeOptions},
    meter::savings::{self as wire, ComparisonObservation, ComparisonRequest, ObservationMode},
    Request,
};
use clap::{Subcommand, ValueEnum};
use sha2::{Digest, Sha256};
use std::{
    ffi::{OsStr, OsString},
    os::unix::{ffi::OsStrExt, fs::PermissionsExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum Mode {
    Off,
    On,
}
#[derive(Debug, Subcommand)]
pub(crate) enum SavingsCommand {
    /// Run one explicitly supplied workload and record its observation.
    #[command(
        after_help = "Run this command once for each intentionally chosen off and on observation. Use the same scope for the same workload and measurement conditions. ARC-on includes queue and wrapper time. The observation receipt, including its ID, is printed to stderr; child output retains its streams. ARC never repeats the workload. Only digests of argv, executable, current directory and scope are recorded, with a content revision of the executable, its script interpreter and file arguments read before and after the run; other inputs, such as a source tree, are what the scope declares. Inline shell commands, shells that read their program from standard input or take other options, and env-selected commands have unverifiable dependencies and are not comparable. A changed or unreadable revision also makes the observation non-comparable. The workload retains the caller's session, controlling terminal and standard streams; the ARC-on wrapper retains its usual process-group behavior. On macOS it also inherits one marker descriptor, a pipe read end that returns end-of-file. Descendants are identified by that marker or by a previously identified creator, not by shared session or group membership. A descendant whose creator was never observed and who closes the marker may no longer be identifiable. A stop or continue of the observer's process group is applied to identified workload processes. Signals sent to the observer cancel the run: a cancellation seen at the launch gate prevents the workload from starting. A signal received after the last check may not prevent launch if it remains blocked by the inherited signal mask. After launch the signal is forwarded to identified processes, which are continued so that a stopped process receives it. After a cancelled workload exits, identified survivors are terminated; a cancelled run is not recorded. If the observer ends, identified workload processes are terminated."
    )]
    Observe {
        #[arg(long, value_enum)]
        mode: Mode,
        #[arg(long)]
        scope: String,
        #[arg(last = true, required = true)]
        command: Vec<OsString>,
    },
    /// Compare a recorded ARC-off baseline with an ARC-on observation.
    #[command(
        after_help = "The Estimated model is (off elapsed - on elapsed) / off elapsed × 100, using one matched recorded pair. Reclaimed allocated bytes, when recorded, are reported separately. A negative value is retained. This comparison does not establish a causal saving."
    )]
    Compare {
        #[arg(long)]
        baseline: String,
        #[arg(long)]
        observation: String,
        #[arg(long, required = true)]
        json: bool,
    },
}

const UNSUPPORTED: &str =
    "UNSUPPORTED_CAPABILITY\nSavings observations require a compatible daemon.";
const CANCELLED: &str = "SAVINGS_CANCELLED\nThe workload was signalled and reaped, and identified surviving descendants were terminated. No observation was recorded; the workload is not retried.";
const CANCELLED_AFTER_EXIT: &str = "SAVINGS_CANCELLED\nCancelled after the workload exited. No observation was recorded; the workload is not retried.";
const NOT_STARTED: &str =
    "SAVINGS_CANCELLED\nCancelled before the workload started. No observation was recorded.";
const FAILURE: &str = "SAVINGS_UNAVAILABLE\nThe savings record or read could not be confirmed. No workload is retried.";

fn exchange(
    socket: &Path,
    op: &'static str,
    payload: serde_json::Value,
    continuity: &Continuity,
    holder: u32,
) -> Result<serde_json::Value, String> {
    exchange_before(
        socket,
        op,
        payload,
        continuity,
        holder,
        Instant::now() + Duration::from_secs(2),
    )
}

fn exchange_before(
    socket: &Path,
    op: &'static str,
    payload: serde_json::Value,
    continuity: &Continuity,
    holder: u32,
    deadline: Instant,
) -> Result<serde_json::Value, String> {
    let mut request = Request::new(crate::request_id(), op);
    request.payload = payload;
    let reply = exchange_until(
        socket,
        &request,
        deadline,
        &|| false,
        &mut false,
        ExchangeOptions {
            continuity: Some(continuity),
            retry_busy: op == wire::OPERATION_RECORD,
        },
    )
    .map_err(|_| FAILURE.to_owned())?;
    if continuity.identity().is_none_or(|p| p.pid != holder) {
        return Err(FAILURE.into());
    }
    Ok(reply)
}

pub(super) fn dispatch(socket: &Path, command: SavingsCommand) -> Result<(), String> {
    let holder =
        advertisement::holder(socket, wire::ADVERTISEMENT).ok_or_else(|| UNSUPPORTED.to_owned())?;
    let continuity = Continuity::default();
    match command {
        SavingsCommand::Compare {
            baseline,
            observation,
            ..
        } => {
            let query = ComparisonRequest {
                baseline_id: baseline,
                observation_id: observation,
            };
            if !query.is_valid() {
                return Err("INVALID_REQUEST\nInvalid observation ID.".into());
            }
            let value = exchange(
                socket,
                wire::OPERATION_COMPARE,
                serde_json::to_value(query).map_err(|_| FAILURE)?,
                &continuity,
                holder,
            )?;
            wire::decode_report(&value).map_err(|_| FAILURE)?;
            println!("{}", serde_json::to_string(&value).map_err(|_| FAILURE)?);
            Ok(())
        }
        SavingsCommand::Observe {
            mode,
            scope,
            command,
        } => observe(socket, holder, &continuity, mode, &scope, &command),
    }
}

fn digest(parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
fn executable(program: &OsStr) -> Option<PathBuf> {
    let path = Path::new(program);
    let candidate = if program.as_bytes().contains(&b'/') {
        Some(path.to_path_buf())
    } else {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|p| p.join(program))
                .find(|p| {
                    p.metadata()
                        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                })
        })
    }?;
    candidate.canonicalize().ok().filter(|p| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}
fn observe(
    socket: &Path,
    holder: u32,
    continuity: &Continuity,
    mode: Mode,
    scope: &str,
    argv: &[OsString],
) -> Result<(), String> {
    if scope.trim().is_empty()
        || scope.len() > 256
        || argv.is_empty()
        || argv.len() > 256
        || argv.iter().map(|a| a.as_bytes().len()).sum::<usize>() > 65536
    {
        return Err("INVALID_REQUEST\nSupply a bounded scope and executable.".into());
    }
    let executable = executable(&argv[0]).ok_or_else(|| {
        "SPAWN_FAILED\nNo child was started. Check the executable and execution permissions."
            .to_owned()
    })?;
    let cwd = std::env::current_dir()
        .and_then(|p| p.canonicalize())
        .map_err(|_| "INVALID_REQUEST\nCurrent directory unavailable.")?;
    let mut parts: Vec<&[u8]> = vec![
        b"arc-savings-workload-v1",
        executable.as_os_str().as_bytes(),
        cwd.as_os_str().as_bytes(),
    ];
    parts.extend(argv.iter().map(|a| a.as_bytes()));
    let workload_digest = digest(&parts);
    let scope_digest = digest(&[b"arc-savings-scope-v1", scope.as_bytes()]);
    // Verify the advertising daemon before starting the one explicit workload.
    let preflight = exchange(
        socket,
        wire::OPERATION_LATEST,
        serde_json::json!({}),
        continuity,
        holder,
    )?;
    wire::decode_report(&preflight).map_err(|_| FAILURE)?;
    let id = arc_core::process_identity::random_job_id().map_err(|_| FAILURE)?;
    // Read outside the timed interval; equal reads bracket the execution.
    let revision_before = revision::digest(&executable, &cwd, argv);
    let (program, arguments) = match mode {
        Mode::Off => (executable.clone(), argv.to_vec()),
        Mode::On => {
            let program = std::env::current_exe().map_err(|_| FAILURE)?;
            let mut arguments = vec![program.as_os_str().to_owned(), "exec".into(), "--".into()];
            arguments.extend_from_slice(argv);
            (program, arguments)
        }
    };
    let supervisor = supervise::Supervisor::install().map_err(|_| FAILURE)?;
    let (status, timing, root) = match supervisor.run(&program, &arguments) {
        Ok(supervise::Run::Reaped {
            status,
            cancelled: None,
            timing,
            root,
        }) if supervisor.cancellation().is_none() => (status, timing, root),
        Ok(supervise::Run::Reaped {
            cancelled: Some(signal),
            ..
        }) => supervisor.abandon(CANCELLED, signal),
        Ok(supervise::Run::Reaped { .. }) => {
            // The signal arrived after the workload exited; nothing to stop.
            let signal = supervisor.cancellation().ok_or(FAILURE)?;
            supervisor.abandon(CANCELLED_AFTER_EXIT, signal)
        }
        Ok(supervise::Run::NotStarted { signal }) => supervisor.abandon(NOT_STARTED, signal),
        Ok(supervise::Run::CleanupIncomplete { error, signal }) => {
            supervisor.abandon(&supervise::incomplete_report(&error), signal)
        }
        Err(_) => {
            const SPAWN: &str =
                "SPAWN_FAILED\nNo observation was recorded; the workload was not retried.";
            if let Some(signal) = supervisor.cancellation() {
                supervisor.abandon(SPAWN, signal)
            }
            return Err(SPAWN.into());
        }
    };
    drop(supervisor);
    let workload_revision = revision_before
        .filter(|before| revision::digest(&executable, &cwd, argv).as_ref() == Some(before));
    let outcome = if let Some(code) = status.code().and_then(|c| u8::try_from(c).ok()) {
        arc_ipc::meter::TerminalOutcome::Exited { code }
    } else if let Some(signal) = status.signal().and_then(|s| u8::try_from(s).ok()) {
        arc_ipc::meter::TerminalOutcome::Signaled {
            signal,
            core_dumped: status.core_dumped(),
        }
    } else {
        return Err(FAILURE.into());
    };
    let managed_job_id = if matches!(mode, Mode::On) {
        Some(verified_job(
            socket,
            continuity,
            holder,
            root,
            timing.started_at_ms,
            timing.finished_at_ms,
            &outcome,
        )?)
    } else {
        None
    };
    let observation = ComparisonObservation {
        id: id.clone(),
        mode: match mode {
            Mode::Off => ObservationMode::Off,
            Mode::On => ObservationMode::On,
        },
        workload_digest,
        workload_revision,
        scope_digest,
        started_at_ms: timing.started_at_ms,
        finished_at_ms: timing.finished_at_ms,
        elapsed_ns: timing.elapsed_ns,
        outcome,
        basis: wire::MODEL_BASIS.into(),
        managed_job_id,
    };
    if !observation.is_valid() {
        return Err(FAILURE.into());
    }
    let value = exchange(
        socket,
        wire::OPERATION_RECORD,
        serde_json::to_value(&observation).map_err(|_| FAILURE)?,
        continuity,
        holder,
    )
    .map_err(|_| format!("{FAILURE}\nObservation ID: {id}"))?;
    if value != serde_json::json!({"id": id}) {
        return Err(format!("{FAILURE}\nObservation ID: {id}"));
    }
    eprintln!(
        "ARC savings observation: {}",
        serde_json::to_string(&observation).map_err(|_| FAILURE)?
    );
    if let Some(code) = status.code() {
        if code != 0 {
            std::process::exit(code);
        }
    }
    if let Some(signal) = status.signal() {
        // Preserve the explicitly run workload's native signal outcome after
        // recording its observation, just as the ordinary wrapper does.
        supervise::reraise(signal);
    }
    Ok(())
}

/// A fail-open wrapper may run a workload without tracking it. Such a run is
/// never recorded as ARC-on: bind it to the wrapper's captured process identity
/// and a terminal job with an attached child and matching outcome.
fn verified_job(
    socket: &Path,
    continuity: &Continuity,
    holder: u32,
    observer: arc_core::process_identity::ProcessIdentity,
    started: u64,
    finished: u64,
    outcome: &arc_ipc::meter::TerminalOutcome,
) -> Result<String, String> {
    use arc_ipc::jobs::{StatusRequest, StatusResult, OPERATION_JOB_STATUS};
    let deadline = Instant::now() + Duration::from_secs(2);
    let call = |query| -> Result<StatusResult, String> {
        let value = exchange_before(
            socket,
            OPERATION_JOB_STATUS,
            serde_json::to_value(query).map_err(|_| FAILURE)?,
            continuity,
            holder,
            deadline,
        )?;
        let result: StatusResult = serde_json::from_value(value).map_err(|_| FAILURE)?;
        if result.is_valid() {
            Ok(result)
        } else {
            Err(FAILURE.into())
        }
    };
    let StatusResult::Recent { jobs, .. } = call(StatusRequest::Recent {})? else {
        return Err(FAILURE.into());
    };
    for summary in jobs
        .into_iter()
        .filter(|j| j.registered_at_ms >= started && j.registered_at_ms <= finished)
    {
        let StatusResult::Found { job } = call(StatusRequest::ById {
            job_id: summary.job_id.clone(),
        })?
        else {
            continue;
        };
        let matches = match (outcome, &job.outcome) {
            (
                arc_ipc::meter::TerminalOutcome::Exited { code: a },
                Some(arc_ipc::jobs::Outcome::Exited { code: b }),
            ) => a == b,
            (
                arc_ipc::meter::TerminalOutcome::Signaled {
                    signal: a,
                    core_dumped: ca,
                },
                Some(arc_ipc::jobs::Outcome::Signaled {
                    signal: b,
                    core_dumped: cb,
                }),
            ) => a == b && ca == cb,
            _ => false,
        };
        if job.observer == observer
            && job.child.is_some()
            && matches
            && job.completed_at_ms.is_some_and(|t| t <= finished)
        {
            return Ok(job.job_id.as_str().to_owned());
        }
    }
    Err(FAILURE.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn observation_arguments_are_explicit_and_digest_framing_is_unambiguous() {
        let parsed = crate::Cli::try_parse_from([
            "arcctl",
            "meter",
            "savings",
            "observe",
            "--mode",
            "off",
            "--scope",
            "same scope",
            "--",
            "/bin/echo",
            "two words",
        ])
        .unwrap();
        assert!(
            matches!(parsed.command, crate::Command::Meter { command: super::super::MeterCommand::Savings { command: SavingsCommand::Observe { mode: Mode::Off, scope, command } } } if scope == "same scope" && command[1] == "two words")
        );
        assert!(crate::Cli::try_parse_from([
            "arcctl",
            "meter",
            "savings",
            "observe",
            "--mode",
            "off",
            "--",
            "/bin/echo"
        ])
        .is_err());
        assert_ne!(digest(&[b"ab", b"c"]), digest(&[b"a", b"bc"]));
        assert_ne!(digest(&[b"abc"]), digest(&[b"abc", b""]));
    }
}
