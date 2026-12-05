//! Lane A (task-2a; TRF-022): expected durations for expected-time backfill.
//! The rule is `arc_policy::learning::backfill`; the queue walk is
//! `jobs::traffic::scheduling::expected`.
//!
//! A job's expected duration is the P95 of the recorded durations of its
//! `WorkloadSignature` (the learning history's per-job duration receipts)
//! when `learning.enabled` is ON and the signature's learned confidence
//! reaches `backfill_confidence_threshold`; otherwise the static class
//! estimate. Reading an estimate writes nothing.
use crate::jobs::{JobError, JobResult};
use arc_ipc::jobs::JobId;
use arc_policy::learning::{
    backfill::{self as rules, Expected},
    LearnedEvidence,
};
use arc_traffic::TrafficClass;
use rusqlite::{Connection, OptionalExtension};

/// Recorded durations read for one P95, newest first.
const MAX_DURATIONS: i64 = 64;

/// One job's expected duration with the evidence it rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    pub expected: Expected,
    pub signature: String,
    pub sample_count: u64,
    pub confidence_permille: u32,
}

impl Estimate {
    /// Evidence of an expected-time backfill decision: the short job's
    /// expected duration and completion, the waiting job's earliest start.
    pub fn evidence(&self, completion_at_ms: u64, waiting_start_at_ms: u64) -> LearnedEvidence {
        let mut evidence = LearnedEvidence::new(&self.signature);
        evidence.sample_count = self.sample_count;
        evidence.confidence_permille = self.confidence_permille;
        evidence.expected_duration_ms = Some(self.expected.duration_ms);
        evidence.expected_completion_at_ms = Some(completion_at_ms);
        evidence.waiting_start_at_ms = Some(waiting_start_at_ms);
        evidence.estimate_basis = Some(self.expected.basis);
        evidence
    }
}

/// The expected duration of the recorded short job `job_id` of `class`.
pub fn expected(connection: &Connection, job_id: &str, class: TrafficClass) -> JobResult<Estimate> {
    let tuning = super::tuning();
    let id = JobId::try_from(job_id.to_owned()).map_err(|_| JobError::StorageFailure)?;
    let signature = match crate::jobs::get(connection, &id)? {
        Some(job) => super::signature(connection, &job)?,
        None => None,
    };
    let static_estimate = |key: String| Estimate {
        expected: rules::expected(&tuning, class, None, 0.0),
        signature: key,
        sample_count: 0,
        confidence_permille: 0,
    };
    let Some(signature) = signature else {
        return Ok(static_estimate(
            arc_policy::learning::class_tag(class).to_owned(),
        ));
    };
    let key = signature.key();
    if !super::gate(connection)?.learning_active() {
        return Ok(static_estimate(key));
    }
    let stats: Option<(i64, f64)> = connection
        .query_row(
            "SELECT sample_count,confidence FROM policy_learning_stats WHERE signature_key=?1",
            [&key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((samples, confidence)) = stats else {
        return Ok(static_estimate(key));
    };
    let mut statement = connection.prepare_cached(
        "SELECT CAST(json_extract(s.state_json,'$.duration_ms') AS INTEGER)
         FROM policy_prediction_errors e
         JOIN policy_states s ON s.key='policy.learning.terminal-duration.'||e.job_id
         WHERE e.signature_key=?1 AND json_extract(s.state_json,'$.duration_ms') IS NOT NULL
         ORDER BY e.recorded_at_ms DESC, e.rowid DESC LIMIT ?2",
    )?;
    let mut durations = statement
        .query_map(rusqlite::params![key, MAX_DURATIONS], |row| {
            row.get::<_, i64>(0)
        })?
        .map(|duration| u64::try_from(duration?).map_err(|_| JobError::StorageFailure))
        .collect::<JobResult<Vec<_>>>()?;
    let expected = rules::expected(&tuning, class, rules::p95_ms(&mut durations), confidence);
    Ok(Estimate {
        expected,
        signature: key,
        sample_count: u64::try_from(samples).map_err(|_| JobError::StorageFailure)?,
        confidence_permille: ((confidence * 1000.0).floor() as u32).min(1000),
    })
}
