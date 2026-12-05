//! Preparation with the TRF-020/TRF-021 answers (Lane A).
//!
//! A job whose enqueue carried a fingerprint may be answered `Superseded`
//! (the caller writes `SUPERSEDED` and exits 75) or `Joined` (the caller
//! replays its twin's result, see `replay.rs`). A joiner that falls back
//! prepares once more under a new job ID with coalescible I/O cleared and
//! its source tree re-read, so it is admitted normally, takes exactly one
//! permit and starts exactly one child, can neither join again nor spool,
//! and supersedes only checks queued for an older tree.
use super::{
    super::{
        admission_facts::AdmissionFacts,
        governor::{self, Prepared},
        preparation,
        signals::Signals,
        traffic::Mode,
        transport::{self, Continuity, Failure},
    },
    replay,
};
use arc_core::process_identity::random_job_id;
use arc_ipc::jobs::{JobId, ProcessIdentity};
use std::{
    path::Path,
    process::ExitCode,
    time::{Duration, Instant},
};

const OPERATION: &str = "traffic.coalesce";

/// One `traffic.coalesce` exchange; `None` on any failure.
pub(super) fn call(
    socket: &Path,
    payload: serde_json::Value,
    continuity: Option<&Continuity>,
) -> Option<serde_json::Value> {
    transport::call_until_with_continuity(
        socket,
        OPERATION,
        payload,
        Instant::now() + Duration::from_secs(10),
        &|| false,
        &mut false,
        continuity,
    )
    .ok()
}

/// The admitted job: its ID, mode and whether it may spool as a twin.
pub(super) struct Admitted {
    pub job_id: JobId,
    pub tracking: Mode,
    pub spool: bool,
}

pub(super) fn prepare(
    socket: &Path,
    observer: &ProcessIdentity,
    classification: arc_detector::Classification,
    mut facts: AdmissionFacts,
    preparation_now: &dyn Fn() -> Instant,
    signals: &Signals,
) -> Result<Admitted, ExitCode> {
    loop {
        let Ok(job_id) =
            random_job_id().and_then(|s| JobId::try_from(s).map_err(std::io::Error::other))
        else {
            return Err(preparation::stopped(transport::Failure::Local));
        };
        let fingerprint = facts.fingerprint.clone();
        let spool = fingerprint
            .as_ref()
            .is_some_and(|f| f.coalescible_io && f.source_tree.is_some());
        // Endpoint capture can use its own bounded I/O budget. Registration and
        // claim share a separate budget beginning only after capture completes.
        let deadline = preparation::deadline(preparation_now());
        let prepared = governor::prepare_with_facts(
            socket,
            &job_id,
            observer,
            classification,
            facts.clone(),
            deadline,
            signals,
        );
        let (twin, continuity) = match prepared {
            Ok(Prepared::Mode(tracking)) => {
                return Ok(Admitted {
                    job_id,
                    tracking: *tracking,
                    spool,
                })
            }
            Ok(Prepared::Superseded { newer }) => return Err(replay::superseded(&job_id, &newer)),
            Ok(Prepared::Joined { twin, continuity }) => (twin, continuity),
            Err(Failure::Cancelled) if spool => {
                // The interrupt may have raced a `Joined` reply.
                replay::release(socket, &job_id, observer);
                return Err(preparation::stopped(Failure::Cancelled));
            }
            Err(error) => return Err(preparation::stopped(error)),
        };
        let joiner = replay::Joiner {
            socket,
            job: &job_id,
            observer,
            twin: &twin,
            continuity: &continuity,
            tree: fingerprint.and_then(|f| f.source_tree),
        };
        match replay::join(&joiner, &|| signals.interrupted()) {
            Ok(code) => return Err(code),
            Err(()) => match facts.fingerprint.as_mut() {
                Some(fingerprint) => {
                    fingerprint.coalescible_io = false;
                    // The fallback job is newer than every job queued
                    // meanwhile: it carries the tree as it is now (or none
                    // when unknown), never the one read at the first
                    // enqueue, so it cannot supersede a current check.
                    let env: Vec<_> = std::env::vars_os().collect();
                    fingerprint.source_tree = super::super::fingerprint::source_tree(&env);
                }
                None => return Err(preparation::stopped(Failure::InvalidReply)),
            },
        }
    }
}
