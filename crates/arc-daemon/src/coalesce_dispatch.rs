//! TRF-020 coalescing, the wrappers' side (Lane A): `traffic.coalesce`.
//!
//! Admission itself (`arc_storage` `coalesce::queued`) links a joiner to
//! its running twin. This operation carries the rest, each request from the
//! authenticated wrapper that owns the named job:
//! - `open_spool` (twin, after its grant, before its spawn): the path of its
//!   open spool under the ARC data directory and the internal byte limit
//!   (`coalesce_spool_max_bytes` of the explicit daemon tuning file). An
//!   error means "do not tee".
//! - `close_spool` (twin, after its child exited and both streams drained,
//!   before completion): the spooled byte count and whether it overflowed.
//!   Once closed no new joiner can link; with no joiner the spool is
//!   discarded and the reply tells the twin to remove its files.
//! - `twin` (joiner, polled): `running`, `ready` (exit code and spool) or
//!   `fallback` with the cause (`spool_full`, `twin_crashed`).
//! - `resolve` (joiner): `replayed`, or a fallback cause. A fallback also
//!   records a `cancel/cancelled` decision for the joined job, which ends
//!   there; its caller runs the command once under a new job. `cancelled`
//!   (an interrupted joiner, which runs nothing) removes its still-`joined`
//!   link, so the twin's spool no longer waits for it, and records the same
//!   decision. `last` tells the final joiner to remove the spool files of
//!   the named `twin_job_id`.
//!
//! Nothing here signals, grants or starts anything. Called from
//! `policy_dispatch::dispatch`; executed on the single writer as
//! `Input::Coalesce` through `db_worker::policy`.
use super::{write, Handler, Input, RuntimeLimits, Value};
use crate::runtime_metrics::RuntimeMetrics;
use arc_ipc::{
    jobs::{JobId, Outcome, ProcessIdentity},
    Request, Response, PROTOCOL_VERSION,
};
use arc_policy::{DecisionKind, DecisionReason, NegotiatedReason, ObservationProvider};
use arc_storage::jobs::JobError as E;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{sync::Arc, time::Instant};
use tokio::net::UnixStream;

pub(crate) const OPERATION: &str = "traffic.coalesce";
const MAX_PAYLOAD_BYTES: usize = 4096;
const MAX_SAFE: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Query {
    OpenSpool {
        job_id: JobId,
        observer: ProcessIdentity,
    },
    CloseSpool {
        job_id: JobId,
        observer: ProcessIdentity,
        byte_count: u64,
        overflowed: bool,
    },
    Twin {
        job_id: JobId,
        observer: ProcessIdentity,
    },
    Resolve {
        job_id: JobId,
        observer: ProcessIdentity,
        resolution: Resolution,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Resolution {
    Replayed,
    TreeChanged,
    SpoolFull,
    TwinCrashed,
    Restart,
    Cancelled,
}

impl Resolution {
    fn cause(self) -> Option<&'static str> {
        match self {
            Self::Replayed | Self::Cancelled => None,
            Self::TreeChanged => Some("tree_changed"),
            Self::SpoolFull => Some("spool_full"),
            Self::TwinCrashed => Some("twin_crashed"),
            Self::Restart => Some("restart"),
        }
    }
}

impl Query {
    pub(crate) fn observer(&self) -> &ProcessIdentity {
        match self {
            Self::OpenSpool { observer, .. }
            | Self::CloseSpool { observer, .. }
            | Self::Twin { observer, .. }
            | Self::Resolve { observer, .. } => observer,
        }
    }
    fn job_id(&self) -> &JobId {
        match self {
            Self::OpenSpool { job_id, .. }
            | Self::CloseSpool { job_id, .. }
            | Self::Twin { job_id, .. }
            | Self::Resolve { job_id, .. } => job_id,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum TwinState {
    Running {},
    Ready {
        exit_code: u8,
        spool_path: String,
        byte_count: u64,
    },
    Fallback {
        cause: Resolution,
    },
}

fn decode(request: &Request) -> Option<Result<Query, &'static str>> {
    if request.operation != OPERATION || request.protocol_version != PROTOCOL_VERSION {
        return None;
    }
    let valid = |query: &Query| {
        query.observer().is_valid()
            && match query {
                Query::CloseSpool { byte_count, .. } => *byte_count <= MAX_SAFE,
                _ => true,
            }
    };
    Some(
        (request.payload.to_string().len() <= MAX_PAYLOAD_BYTES)
            .then(|| serde_json::from_value::<Query>(request.payload.clone()).ok())
            .flatten()
            .filter(valid)
            .ok_or(arc_ipc::ERROR_INVALID_REQUEST),
    )
}

pub(super) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    handler: Option<&Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    let Some(query) = decode(request) else {
        return false;
    };
    let deadline = Instant::now() + limits.db_response_timeout;
    let error = |code| Response::error(&request.request_id, code);
    let Some(handler) = handler else {
        write(
            stream,
            &error(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY),
            deadline,
            metrics,
        )
        .await;
        return true;
    };
    let work_end = deadline
        - limits
            .write_timeout
            .min(deadline.saturating_duration_since(Instant::now()) / 2);
    let response = match (query, crate::platform::peer_pid(stream)) {
        (Err(code), _) => error(code),
        (_, Err(_)) => error(arc_ipc::ERROR_INVALID_REQUEST),
        (Ok(query), Ok(peer)) => match tokio::time::timeout_at(
            tokio::time::Instant::from_std(work_end),
            handler(Input::Coalesce(query), peer, work_end),
        )
        .await
        .unwrap_or(Err(arc_ipc::ERROR_DB_BUSY))
        {
            Ok(Value::Read(value)) => Response::ok(&request.request_id, value),
            Err(code) => error(code),
            Ok(_) => error(arc_ipc::ERROR_DB_BUSY),
        },
    };
    write(stream, &response, deadline, metrics).await;
    true
}

/// Run one authenticated request on the single writer.
pub(crate) fn execute(
    connection: &mut Connection,
    query: Query,
    provider: &dyn ObservationProvider,
    max_spool_bytes: u64,
    now: u64,
) -> Result<serde_json::Value, E> {
    let now = now.min(MAX_SAFE);
    if let Query::Resolve {
        job_id, resolution, ..
    } = &query
    {
        let (job_id, resolution) = (job_id.clone(), *resolution);
        return arc_storage::policy::transaction(connection, provider, |tx, effective| {
            owned(tx, &query)?;
            resolve(tx, &job_id, resolution, effective, now)
        });
    }
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    owned(&tx, &query)?;
    let job = query.job_id().as_str();
    let value = match &query {
        Query::OpenSpool { .. } => {
            let path: Option<String> = tx
                .query_row(
                    "SELECT s.spool_path FROM job_output_spools s
                     JOIN traffic_entries t ON t.job_id=s.job_id
                     WHERE s.job_id=?1 AND s.state='open' AND t.state IN ('RESERVED','RUNNING')",
                    [job],
                    |row| row.get(0),
                )
                .optional()?;
            json!({"spool_path": path.ok_or(E::InvalidTransition)?, "max_bytes": max_spool_bytes})
        }
        Query::CloseSpool {
            byte_count,
            overflowed,
            ..
        } => {
            let joiners = joined(&tx, job)?;
            let state = if joiners > 0 { "closed" } else { "discarded" };
            tx.execute(
                "UPDATE job_output_spools SET state=?2,byte_count=?3,overflowed=?4,
                   closed_at_ms=max(opened_at_ms,?5) WHERE job_id=?1 AND state='open'",
                params![job, state, *byte_count as i64, overflowed, now as i64],
            )?;
            json!({"joiners": joiners})
        }
        Query::Twin { .. } => {
            serde_json::to_value(twin(&tx, query.job_id())?).map_err(|_| E::StorageFailure)?
        }
        Query::Resolve { .. } => unreachable!("resolved above"),
    };
    tx.commit()?;
    Ok(value)
}

/// The named job exists and belongs to the authenticated observer.
fn owned(connection: &Connection, query: &Query) -> Result<(), E> {
    let job = arc_storage::jobs::get(connection, query.job_id())?.ok_or(E::InvalidTransition)?;
    if job.observer != *query.observer() {
        return Err(E::Conflict);
    }
    Ok(())
}

fn joined(connection: &Connection, twin: &str) -> Result<i64, E> {
    Ok(connection.query_row(
        "SELECT count(*) FROM job_coalesce_links WHERE twin_job_id=?1 AND state='joined'",
        [twin],
        |row| row.get(0),
    )?)
}

/// The joiner's link, which must still be `joined` for a `twin` read.
fn link(connection: &Connection, joiner: &JobId) -> Result<(JobId, String), E> {
    let (twin, state): (String, String) = connection
        .query_row(
            "SELECT twin_job_id,state FROM job_coalesce_links WHERE joiner_job_id=?1",
            [joiner.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or(E::InvalidTransition)?;
    Ok((JobId::try_from(twin).map_err(|_| E::StorageFailure)?, state))
}

fn twin(connection: &Connection, joiner: &JobId) -> Result<TwinState, E> {
    let (twin, state) = link(connection, joiner)?;
    if state != "joined" {
        return Err(E::InvalidTransition);
    }
    let spool: Option<(String, String, i64, bool)> = connection
        .query_row(
            "SELECT spool_path,state,byte_count,overflowed FROM job_output_spools WHERE job_id=?1",
            [twin.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let entry: Option<String> = connection
        .query_row(
            "SELECT state FROM traffic_entries WHERE job_id=?1",
            [twin.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    let outcome = arc_storage::jobs::get(connection, &twin)?.and_then(|job| job.outcome);
    let fallback = |cause| TwinState::Fallback { cause };
    Ok(match (spool, outcome) {
        (None, _) => fallback(Resolution::TwinCrashed),
        (Some((_, _, _, true)), _) => fallback(Resolution::SpoolFull),
        (Some((path, spool_state, bytes, false)), Some(Outcome::Exited { code })) => {
            if spool_state == "closed" {
                TwinState::Ready {
                    exit_code: code,
                    spool_path: path,
                    byte_count: u64::try_from(bytes).map_err(|_| E::StorageFailure)?,
                }
            } else {
                fallback(Resolution::TwinCrashed)
            }
        }
        (Some(_), Some(_)) => fallback(Resolution::TwinCrashed),
        (Some(_), None) => match entry.as_deref() {
            Some("RESERVED" | "RUNNING" | "RETAINED") => TwinState::Running {},
            _ => fallback(Resolution::TwinCrashed),
        },
    })
}

fn resolve(
    tx: &Connection,
    joiner: &JobId,
    resolution: Resolution,
    effective: &arc_policy::EffectivePolicy,
    now: u64,
) -> Result<serde_json::Value, E> {
    let (twin, state) = link(tx, joiner)?;
    let target = match resolution {
        Resolution::Replayed => "replayed",
        Resolution::Cancelled => "cancelled",
        _ => "fallback",
    };
    if state == "joined" && target == "cancelled" {
        // The migration's link states name delivered or run outcomes only;
        // an interrupted joiner ran nothing, so its link is dropped and the
        // decision rows (`coalesced`, then `cancelled`) keep the history.
        tx.execute(
            "DELETE FROM job_coalesce_links WHERE joiner_job_id=?1 AND state='joined'",
            [joiner.as_str()],
        )?;
        cancelled(tx, joiner, effective, now)?;
    } else if state == "joined" {
        tx.execute(
            "UPDATE job_coalesce_links SET state=?2,fallback_cause=?3,
               resolved_at_ms=max(linked_at_ms,?4) WHERE joiner_job_id=?1 AND state='joined'",
            params![joiner.as_str(), target, resolution.cause(), now as i64],
        )?;
        if target == "fallback" {
            // The joined job ends here; its caller runs the command itself
            // under a new job, with its own admission decisions.
            cancelled(tx, joiner, effective, now)?;
        }
    } else if state != target {
        return Err(E::Conflict);
    }
    let last = joined(tx, twin.as_str())? == 0
        && tx.execute(
            "UPDATE job_output_spools SET state='discarded' WHERE job_id=?1 AND state='closed'",
            [twin.as_str()],
        )? == 1;
    Ok(json!({"last": last, "twin_job_id": twin}))
}

fn cancelled(
    tx: &Connection,
    joiner: &JobId,
    effective: &arc_policy::EffectivePolicy,
    now: u64,
) -> Result<(), E> {
    arc_storage::policy::learned::record(
        tx,
        joiner,
        effective,
        DecisionKind::Cancel,
        NegotiatedReason::Recorded(DecisionReason::Cancelled),
        None,
        None,
        now,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(payload: serde_json::Value) -> Request {
        let mut request = Request::new("coalesce", OPERATION);
        request.payload = payload;
        request
    }

    #[test]
    fn only_well_formed_coalesce_requests_are_routed_here() {
        assert_eq!(decode(&Request::new("x", "traffic.job")), None);
        assert_eq!(
            decode(&request(json!({"op": "twin"}))),
            Some(Err(arc_ipc::ERROR_INVALID_REQUEST))
        );
        assert_eq!(
            decode(&request(json!({"op": "drop_table", "job_id": "a"}))),
            Some(Err(arc_ipc::ERROR_INVALID_REQUEST))
        );
        assert_eq!(Resolution::Replayed.cause(), None);
        assert_eq!(Resolution::SpoolFull.cause(), Some("spool_full"));
        assert_eq!(Resolution::Cancelled.cause(), None);
        assert_eq!(
            serde_json::from_value::<Resolution>(json!("tree_changed")).unwrap(),
            Resolution::TreeChanged
        );
    }
}
