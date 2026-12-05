//! Lane B (task-2b; POL-009): learned rebuild costs of Cache GC candidates
//! (`policy_rebuild_costs`). The rules are
//! `arc_policy::learning::rebuild_cost`.
//!
//! A candidate is keyed by its catalogue name within its tracked scope
//! ([`candidate_key`]: the name and a digest of the scope, never a path), so
//! the cost learned from one incarnation orders the next. Each measured
//! ARC-tracked job that produced it (its managed birth) is folded once
//! ([`learn`]): its wall time (registration to exit, from the job's
//! lifecycle) and its Meter CPU (`job_meter_summaries`). Each fold writes the
//! row and one `policy.changed` row (reason `rebuild_cost_ordered`) with the
//! sample count, confidence and learned cost. A producer that did not
//! succeed resets the row to its static tier with `fallback_reason`.
//!
//! The daemon's `sweep::cache::rank::learned` calls [`learn`] and
//! [`estimate`] in the recording transaction only while `learning.enabled`
//! is ON, so OFF freezes every row and the static SWP-023 order holds.
//!
//! Call site (frozen): `learning::observe::completion` calls
//! [`on_completion`]; births are reported after a job exits, so the
//! producing job is joined at ranking time instead and this hook records
//! nothing.
use crate::jobs::JobResult;
use crate::learning::observe::Completion;
use arc_policy::learning::{
    rebuild_cost::{self, Learned, Sample, PRODUCER_NOT_SUCCEEDED},
    LearnedEvidence, LearningReason, PolicyTuning, LEARNING_POLICY_VERSION,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use sha2::{Digest, Sha256};

/// The learned rebuild cost of one candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebuildCost {
    pub cpu_millis: Option<u64>,
    pub wall_ms: Option<u64>,
    pub sample_count: u64,
    pub confidence_permille: u32,
}

pub fn on_completion(_connection: &Connection, _completion: &Completion<'_>) -> JobResult<()> {
    Ok(())
}

/// The candidate key of catalogue directory `name` in the scope `scope`.
pub fn candidate_key(scope: &str, name: &str) -> String {
    let digest = Sha256::digest(scope.as_bytes());
    let hex: String = digest[..12].iter().map(|b| format!("{b:02x}")).collect();
    let name: String = name.chars().take(200).collect();
    format!("cache:{name}@{hex}")
}

fn unsigned(value: Option<i64>) -> Option<u64> {
    value.and_then(|v| u64::try_from(v).ok())
}

struct Row {
    learned: Learned,
    last_job: Option<String>,
}

fn load(connection: &Connection, key: &str) -> JobResult<Option<Row>> {
    Ok(connection
        .query_row(
            "SELECT sample_count,estimate_wall_ms,estimate_cpu_millis,
               json_extract(detail_json,'$.last_job') FROM policy_rebuild_costs
             WHERE candidate_key=?1",
            [key],
            |row| {
                Ok(Row {
                    learned: Learned {
                        sample_count: unsigned(row.get(0)?).unwrap_or(0),
                        wall_ms: unsigned(row.get(1)?),
                        cpu_millis: unsigned(row.get(2)?),
                    },
                    last_job: row.get(3)?,
                })
            },
        )
        .optional()?)
}

/// The measured cost of a terminal job; `None` while it has not finished.
fn measured(connection: &Connection, job_id: &str) -> JobResult<Option<Sample>> {
    Ok(connection
        .query_row(
            "SELECT j.state,j.finished_at-coalesce(j.started_at,j.created_at),
               json_extract(s.report_json,'$.cpu_core_seconds.total')
             FROM jobs j LEFT JOIN job_meter_summaries s ON s.job_id=j.id
             WHERE j.id=?1 AND j.finished_at IS NOT NULL
               AND j.state NOT IN ('REGISTERED','LAUNCHING','RUNNING')",
            [job_id],
            |row| {
                let state: String = row.get(0)?;
                let wall: Option<i64> = row.get(1)?;
                let cpu: Option<f64> = row.get(2)?;
                Ok((state, wall, cpu))
            },
        )
        .optional()?
        .and_then(|(state, wall, cpu)| {
            Some(Sample {
                wall_ms: unsigned(wall)?,
                cpu_millis: cpu
                    .filter(|c| c.is_finite() && *c >= 0.0)
                    .map(|c| (c * 1000.0).round() as u64),
                succeeded: state == "SUCCEEDED",
            })
        }))
}

/// Fold the measured cost of `job_id`, which produced the candidate `key`,
/// once. Call only while `learning.enabled` is ON.
pub fn learn(
    connection: &Connection,
    key: &str,
    kind: &str,
    job_id: &str,
    tuning: &PolicyTuning,
    now_ms: u64,
) -> JobResult<()> {
    let row = load(connection, key)?;
    if row
        .as_ref()
        .is_some_and(|row| row.last_job.as_deref() == Some(job_id))
    {
        return Ok(());
    }
    let Some(sample) = measured(connection, job_id)? else {
        return Ok(());
    };
    let previous = row.map(|row| row.learned).unwrap_or_default();
    let (learned, fallback) = match rebuild_cost::fold(previous, sample) {
        Ok(learned) => (learned, None),
        Err(reason) => (Learned::default(), Some(reason)),
    };
    let confidence = rebuild_cost::confidence(learned.sample_count, tuning);
    let permille = (confidence * 1000.0).round() as u32;
    let host = crate::learning::host_profile();
    let (cores, memory) = crate::adaptive_windows::host_columns(host);
    let kind: String = kind.chars().take(64).collect();
    connection.execute(
        "INSERT INTO policy_rebuild_costs(candidate_key,job_kind,sample_count,estimate_cpu_millis,
           estimate_wall_ms,confidence_permille,host_logical_cores,host_memory_bytes,
           fallback_reason,policy_version,updated_at_ms,detail_json)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
         ON CONFLICT(candidate_key) DO UPDATE SET job_kind=excluded.job_kind,
           sample_count=excluded.sample_count,estimate_cpu_millis=excluded.estimate_cpu_millis,
           estimate_wall_ms=excluded.estimate_wall_ms,
           confidence_permille=excluded.confidence_permille,
           host_logical_cores=excluded.host_logical_cores,
           host_memory_bytes=excluded.host_memory_bytes,
           fallback_reason=excluded.fallback_reason,policy_version=excluded.policy_version,
           updated_at_ms=excluded.updated_at_ms,detail_json=excluded.detail_json",
        params![
            key,
            kind,
            learned.sample_count as i64,
            learned.cpu_millis.map(|v| v as i64),
            learned.wall_ms.map(|v| v as i64),
            permille,
            cores,
            memory,
            fallback,
            LEARNING_POLICY_VERSION,
            now_ms as i64,
            json!({"last_job": job_id}).to_string(),
        ],
    )?;
    let mut evidence = evidence(key, &learned, permille);
    evidence.host_profile = host;
    if fallback == Some(PRODUCER_NOT_SUCCEEDED) {
        // The candidate returns to its static tier: no learned cost.
        evidence.rebuild_cost_wall_ms = None;
        evidence.rebuild_cost_cpu_millis = None;
    }
    crate::learning::audit(
        connection,
        LearningReason::RebuildCostOrdered,
        &evidence,
        now_ms,
    )
}

/// The audited evidence of a candidate's learned cost.
pub fn evidence(key: &str, learned: &Learned, confidence_permille: u32) -> LearnedEvidence {
    let mut evidence = LearnedEvidence::new(key);
    evidence.sample_count = learned.sample_count;
    evidence.confidence_permille = confidence_permille.min(1000);
    evidence.rebuild_cost_wall_ms = learned.wall_ms;
    evidence.rebuild_cost_cpu_millis = learned.cpu_millis;
    evidence
}

/// The stored learned cost of one candidate.
pub fn estimate(connection: &Connection, candidate_key: &str) -> JobResult<Option<RebuildCost>> {
    Ok(connection
        .query_row(
            "SELECT estimate_cpu_millis,estimate_wall_ms,sample_count,confidence_permille
             FROM policy_rebuild_costs WHERE candidate_key=?1",
            [candidate_key],
            |row| {
                Ok(RebuildCost {
                    cpu_millis: unsigned(row.get(0)?),
                    wall_ms: unsigned(row.get(1)?),
                    sample_count: unsigned(row.get(2)?).unwrap_or(0),
                    confidence_permille: u32::try_from(row.get::<_, i64>(3)?)
                        .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(3, 0))?,
                })
            },
        )
        .optional()?)
}
