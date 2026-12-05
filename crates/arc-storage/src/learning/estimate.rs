//! Lane C (task-2c; MTR-016 item 1): the Estimated savings of the learned
//! policy against the static L0 policy, for `meter.learning_effect`.
//! Read-only, always labelled `Estimated`, never a measured saving and
//! never a `SavingsReport`.
//!
//! Inputs, all recorded:
//! - the recorded admission decisions: retained `admit` rows of
//!   `policy_decisions` whose learned evidence (POL-004) carries both the
//!   static L0 reservation (`reservation_*_before`) and the learned one
//!   (`reservation_*_after`) and no fallback reason;
//! - the learned statistics (`policy_learning_stats`) of the signatures
//!   those decisions used.
//!
//! The estimate compares the mean reservation per admitted job under the
//! static L0 policy with the learned one, for memory (bytes) and CPU
//! (millicores; `null` when no decision recorded a CPU reservation). Its
//! basis: the learned sample count (the sum over those signatures), the
//! sample-weighted confidence in thousandths, the learning policy version of
//! the newest decision, and the inputs (signature and decision counts, the
//! static policy, the decision window). Without a decision or without a
//! learned sample, the estimate is unavailable with a reason and no values.
use crate::jobs::{JobError, JobResult};
use arc_ipc::meter::learning_effect::{
    EstimateInputs, EstimateLabel, EstimateQuantity, EstimatedValue, SavingsEstimate,
};
use rusqlite::{Connection, OptionalExtension};

/// No retained admission decision recorded a learned reservation.
pub const NO_RECORDED_DECISIONS: &str = "no_recorded_decisions";
/// The decisions' signatures have no learned sample.
pub const NO_LEARNED_SAMPLES: &str = "no_learned_samples";

const DECISIONS: &str = "WITH d AS (
    SELECT rowid AS r, coalesce(recorded_at_ms,created_at) AS at, learned_evidence_json AS e
    FROM policy_decisions
    WHERE decision='admit' AND learned_evidence_json IS NOT NULL
      AND json_valid(learned_evidence_json)
      AND json_type(learned_evidence_json,'$.reservation_memory_before_bytes')='integer'
      AND json_type(learned_evidence_json,'$.reservation_memory_after_bytes')='integer'
      AND coalesce(json_type(learned_evidence_json,'$.fallback_reason'),'null')='null'
      AND json_type(learned_evidence_json,'$.signature')='text')";

/// `(decisions, memory L0, memory learned, CPU L0, CPU learned, from, to)`.
type Means = (
    i64,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<i64>,
    Option<i64>,
);

fn means(connection: &Connection) -> JobResult<Means> {
    const CPU: &str = "json_type(e,'$.reservation_cpu_before_millis')='integer'
        AND json_type(e,'$.reservation_cpu_after_millis')='integer'";
    Ok(connection.query_row(
        &format!(
            "{DECISIONS} SELECT count(*),
               avg(json_extract(e,'$.reservation_memory_before_bytes')),
               avg(json_extract(e,'$.reservation_memory_after_bytes')),
               avg(CASE WHEN {CPU} THEN json_extract(e,'$.reservation_cpu_before_millis') END),
               avg(CASE WHEN {CPU} THEN json_extract(e,'$.reservation_cpu_after_millis') END),
               min(at),max(at) FROM d"
        ),
        [],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            ))
        },
    )?)
}

fn unsigned(n: i64) -> JobResult<u64> {
    u64::try_from(n).map_err(|_| JobError::StorageFailure)
}

fn finite(value: Option<f64>) -> JobResult<Option<f64>> {
    match value {
        Some(v) if !v.is_finite() || v < 0.0 => Err(JobError::StorageFailure),
        v => Ok(v),
    }
}

pub fn read(connection: &Connection, _now_ms: u64) -> JobResult<SavingsEstimate> {
    let (decisions, mem_l0, mem_learned, cpu_l0, cpu_learned, from, to) = means(connection)?;
    let recorded_decisions = unsigned(decisions)?;
    let (signatures, samples, weighted): (i64, Option<i64>, Option<f64>) = connection.query_row(
        &format!(
            "{DECISIONS} SELECT count(*),sum(sample_count),sum(sample_count*confidence)
             FROM policy_learning_stats WHERE sample_count>0
               AND signature_key IN (SELECT DISTINCT json_extract(e,'$.signature') FROM d)"
        ),
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let policy_version: Option<String> = connection
        .query_row(
            &format!(
                "{DECISIONS} SELECT json_extract(e,'$.policy_version') FROM d
                 ORDER BY at DESC,r DESC LIMIT 1"
            ),
            [],
            |row| row.get(0),
        )
        .optional()?
        .flatten()
        .filter(|v: &String| (1..=64).contains(&v.len()));
    let sample_count = unsigned(samples.unwrap_or(0))?;
    let confidence_permille = match (sample_count, finite(weighted)?) {
        (0, _) | (_, None) => 0,
        (n, Some(weighted)) => ((weighted / n as f64) * 1000.0).round().clamp(0.0, 1000.0) as u32,
    };
    let unavailable_reason = if recorded_decisions == 0 {
        Some(NO_RECORDED_DECISIONS)
    } else if sample_count == 0 {
        Some(NO_LEARNED_SAMPLES)
    } else {
        None
    };
    let values = match unavailable_reason {
        Some(_) => Vec::new(),
        None => vec![
            EstimatedValue {
                quantity: EstimateQuantity::ReservedMemoryBytes,
                static_l0: finite(mem_l0)?,
                learned: finite(mem_learned)?,
            },
            EstimatedValue {
                quantity: EstimateQuantity::ReservedCpuMillis,
                static_l0: finite(cpu_l0)?,
                learned: finite(cpu_learned)?,
            },
        ],
    };
    Ok(SavingsEstimate {
        label: EstimateLabel::Estimated,
        sample_count,
        confidence_permille,
        policy_version: policy_version.filter(|_| recorded_decisions > 0),
        inputs: EstimateInputs {
            learned_signatures: unsigned(signatures)?,
            recorded_decisions,
            static_policy: arc_policy::L0_PROFILE.to_owned(),
            window_start_ms: from.map(unsigned).transpose()?,
            window_end_ms: to.map(unsigned).transpose()?,
        },
        unavailable_reason: unavailable_reason.map(str::to_owned),
        values,
    })
}

#[cfg(test)]
#[path = "estimate_tests.rs"]
mod tests;
