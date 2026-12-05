//! Queue-head selection for one admission attempt (AT-TRF-08).
//!
//! `admission::try_grant` asks here which queued entry may be admitted, inside
//! its own IMMEDIATE transaction, and passes the answer to
//! `arc_traffic::decide` as `is_fifo_head`. This is the only place that orders
//! the queue for a grant.
//!
//! The earliest queued entry decides the class, as before. When it carries no
//! project key it is the head: a keyless entry passes nothing and nothing
//! passes it, so a queue without keys is ordered exactly as before. Otherwise
//! every project is represented by its own earliest queued entry (first in,
//! first out within a project), and among the representatives of that class
//! queued ahead of the first keyless entry the head is the one whose project
//! was granted a permit of that class least recently, a project never granted
//! first, ties by sequence. `scheduling` may then select a negotiated
//! project/vendor representative or a bounded priority candidate. No weights,
//! virtual time or second queue are introduced.
//!
//! Reported reasons. A waiter that is not the head still receives the `FIFO`
//! wait reply: it means "not the queue head" and sets the wrapper's poll
//! cadence. Its recorded decision, which diagnostics and the desktop read, is
//! `class_window` when the head was queued after it, so "waiting for an
//! earlier job" is never shown to a job that was passed over.
//!
//! Phase 4 traffic polish: an entry the hold check would hold now (TRF-012
//! disk I/O pressure, TRF-017 resource conflict) never stands at the head or
//! as a barrier, so a held job never stalls jobs it does not concern. With no
//! held entry the selection is exactly the one above.
//!
//! DEV_SERVER and WATCH long leases (TRF-019) are not in this queue: they
//! have their own per-class FIFO (`admission::long_lease`), so a held watch
//! start never stands ahead of a build.
use super::{JobError, JobResult};
use arc_ipc::{
    jobs::JobId,
    traffic::{
        scheduling::{ForegroundSignal, SchedulingFields},
        WaitReason,
    },
};
use arc_policy::{learning::LearnedEvidence, DecisionReason, FairnessReason};
use arc_traffic::{Active, Policy};
use rusqlite::{params, Connection, OptionalExtension};

/// The queued entry that may be admitted now, with today's FIFO head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Head {
    pub sequence: u64,
    pub(super) earliest: u64,
    pub reason: Option<FairnessReason>,
    /// TRF-022: the expected-time backfill evaluated for this attempt.
    pub(super) expected: Option<Box<super::scheduling::Expected>>,
}

impl Head {
    /// The expected-time backfill evidence when `entry` is admitted by it.
    pub(super) fn admitted(&self, entry: u64) -> Option<&LearnedEvidence> {
        let expected = self.expected.as_deref()?;
        (entry == self.sequence)
            .then_some(expected.admitted.as_ref())
            .flatten()
    }

    /// The evidence of `entry`'s refused expected-time backfill: its
    /// expected completion did not fit before the waiting job's start.
    pub(super) fn refused(&self, entry: u64) -> Option<&LearnedEvidence> {
        let expected = self.expected.as_deref()?;
        expected
            .refused
            .iter()
            .find_map(|(sequence, evidence)| (*sequence == entry).then_some(evidence))
    }

    /// The decision recorded for a waiting entry.
    pub(super) fn recorded(&self, entry: u64, reason: WaitReason) -> DecisionReason {
        match reason {
            WaitReason::Fifo if entry < self.sequence => DecisionReason::ClassWindow,
            WaitReason::Fifo => DecisionReason::Fifo,
            WaitReason::ClassWindow => DecisionReason::ClassWindow,
            WaitReason::CpuBudget => DecisionReason::CpuBudget,
            WaitReason::MemoryBudget => DecisionReason::MemoryBudget,
        }
    }
}

const FAIR: &str = "SELECT h.sequence FROM (
       SELECT t.project_key AS project, MIN(t.sequence) AS sequence FROM traffic_entries t
       WHERE t.state='QUEUED' AND t.project_key IS NOT NULL AND t.sequence NOT IN (SELECT value FROM json_each(?2)) AND t.job_id NOT IN (SELECT id FROM jobs WHERE job_class IN ('DEV_SERVER','WATCH')) AND t.sequence < COALESCE(
         (SELECT MIN(n.sequence) FROM traffic_entries n
          WHERE n.state='QUEUED' AND n.project_key IS NULL AND n.sequence NOT IN (SELECT value FROM json_each(?2)) AND n.job_id NOT IN (SELECT id FROM jobs WHERE job_class IN ('DEV_SERVER','WATCH'))), 9223372036854775807)
       GROUP BY t.project_key) h
     JOIN traffic_entries e ON e.sequence=h.sequence JOIN jobs j ON j.id=e.job_id
     WHERE j.job_class=?1
     ORDER BY (SELECT MAX(g.granted_at_ms) FROM traffic_entries g JOIN jobs c ON c.id=g.job_id
               WHERE g.project_key=h.project AND g.root_job_id IS NULL AND c.job_class=?1),
              h.sequence
     LIMIT 1";

/// `policy_of` answers the effective policy of a queued job by id; each
/// candidate is evaluated under its own policy.
pub(super) fn select(
    connection: &Connection,
    active: Active,
    policy_of: &mut dyn FnMut(&str) -> JobResult<Policy>,
    now_ms: u64,
) -> JobResult<Head> {
    let held = super::resource_hold::held_sequences(connection, super::polish::hold_inputs())?;
    let excluded = serde_json::to_string(&held).map_err(|_| JobError::StorageFailure)?;
    let (earliest, keyed, class): (i64, bool, String) = connection.query_row(
        "SELECT t.sequence, t.project_key IS NOT NULL, j.job_class FROM traffic_entries t
         JOIN jobs j ON j.id=t.job_id WHERE t.state='QUEUED'
         AND t.sequence NOT IN (SELECT value FROM json_each(?1))
         AND j.job_class NOT IN ('DEV_SERVER','WATCH') ORDER BY t.sequence LIMIT 1",
        [&excluded],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let head = if keyed {
        connection
            .query_row(FAIR, params![class, excluded], |row| row.get::<_, i64>(0))
            .optional()?
            .ok_or(JobError::StorageFailure)?
    } else {
        earliest
    };
    let unsigned = |value: i64| u64::try_from(value).map_err(|_| JobError::StorageFailure);
    let head = Head {
        sequence: unsigned(head)?,
        earliest: unsigned(earliest)?,
        reason: (head != earliest).then_some(FairnessReason::ProjectFairTurn),
        expected: None,
    };
    super::scheduling::select(connection, active, policy_of, head, &held, now_ms)
}

/// Store only the bounded terminal observation, alongside the authenticated
/// enqueue in the same writer transaction. Absence denotes an old client.
pub(super) fn record_signal(
    connection: &Connection,
    id: &JobId,
    fields: Option<&SchedulingFields>,
    now: u64,
) -> JobResult<()> {
    if let Some(fields) = fields {
        let payload =
            serde_json::to_string(&fields.foreground).map_err(|_| JobError::StorageFailure)?;
        connection.execute("INSERT INTO audit_events(id,severity,event_type,entity_id,payload_redacted_json,created_at) VALUES(?1,'INFO','traffic.scheduling.v1',?2,?3,?4)",
            params![format!("traffic-scheduling-{}",id.as_str()), id.as_str(), payload, now as i64])?;
    }
    Ok(())
}

pub(super) fn signal(connection: &Connection, id: &JobId) -> JobResult<Option<ForegroundSignal>> {
    let value: Option<String> = connection.query_row(
        "SELECT payload_redacted_json FROM audit_events WHERE id=?1 AND event_type='traffic.scheduling.v1' AND entity_id=?2",
        params![format!("traffic-scheduling-{}",id.as_str()),id.as_str()], |row| row.get(0)).optional()?;
    value
        .map(|value| serde_json::from_str(&value).map_err(|_| JobError::StorageFailure))
        .transpose()
}
