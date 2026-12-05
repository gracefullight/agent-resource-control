//! The typed `policy.learning_stats` read (MET-028, POL-002): the stored
//! statistics and prediction errors, most recent first. Unknown values are
//! `null`, never 0.
use super::repo::parse_fallback;
use crate::jobs::{JobError, JobResult};
use arc_ipc::learning::{LearningStats, PredictionError, SignatureStats, MAX_ROWS, SCHEMA_VERSION};
use arc_policy::learning::LearningGate;
use rusqlite::{Connection, Row};

fn unsigned(value: Option<i64>) -> rusqlite::Result<Option<u64>> {
    Ok(value.and_then(|v| u64::try_from(v).ok()))
}

fn rounded(value: Option<f64>) -> Option<u64> {
    value
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v.round() as u64)
}

type Raw<T> = (T, Option<String>);

fn signature(row: &Row<'_>) -> rusqlite::Result<Raw<SignatureStats>> {
    let confidence: f64 = row.get(10)?;
    Ok((
        SignatureStats {
            signature: row.get(0)?,
            class: row.get(1)?,
            tool_family: row.get(2)?,
            project_key: row.get(3)?,
            os_arch: row.get(4)?,
            sample_count: unsigned(Some(row.get(5)?))?.unwrap_or(0),
            ewma_cpu_core_seconds: row
                .get::<_, Option<f64>>(6)?
                .filter(|v| v.is_finite() && *v >= 0.0),
            ewma_peak_rss_bytes: rounded(row.get(7)?),
            ewma_duration_ms: rounded(row.get(8)?),
            p95_peak_rss_bytes: unsigned(row.get(9)?)?,
            confidence_permille: ((confidence.clamp(0.0, 1.0) * 1000.0).floor() as u32).min(1000),
            fallback_reason: None,
            policy_version: row.get(12)?,
            updated_at_ms: unsigned(Some(row.get(13)?))?.unwrap_or(0),
        },
        row.get(11)?,
    ))
}

fn error(row: &Row<'_>) -> rusqlite::Result<PredictionError> {
    Ok(PredictionError {
        job_id: row.get(0)?,
        signature: row.get(1)?,
        basis: row.get(2)?,
        predicted_peak_rss_bytes: unsigned(row.get(3)?)?,
        actual_peak_rss_bytes: unsigned(row.get(4)?)?,
        rss_error_bytes: row.get(5)?,
        rss_error_percent: row.get(6)?,
        predicted_cpu_core_seconds: row.get(7)?,
        actual_cpu_core_seconds: row.get(8)?,
        cpu_error_percent: row.get(9)?,
        policy_version: row.get(10)?,
        recorded_at_ms: unsigned(Some(row.get(11)?))?.unwrap_or(0),
    })
}

pub(super) fn read(
    connection: &Connection,
    gate: LearningGate,
    _now_ms: u64,
) -> JobResult<LearningStats> {
    let limit = MAX_ROWS as i64;
    let raw: Vec<Raw<SignatureStats>> = connection
        .prepare(
            "SELECT signature_key,job_class,tool_family,project_key,os_arch,sample_count,
                    ewma_cpu_core_seconds,ewma_peak_rss_bytes,ewma_duration_ms,
                    p95_peak_rss_bytes,confidence,fallback_reason,policy_version,updated_at_ms
             FROM policy_learning_stats ORDER BY updated_at_ms DESC,signature_key LIMIT ?1",
        )?
        .query_map([limit], signature)?
        .collect::<Result<_, _>>()?;
    let signatures = raw
        .into_iter()
        .map(|(mut stats, fallback)| {
            stats.fallback_reason = parse_fallback(fallback)?;
            Ok(stats)
        })
        .collect::<JobResult<Vec<_>>>()?;
    let prediction_errors = connection
        .prepare(
            "SELECT job_id,signature_key,basis,predicted_peak_rss_bytes,actual_peak_rss_bytes,
                    rss_error_bytes,rss_error_percent,predicted_cpu_core_seconds,
                    actual_cpu_core_seconds,cpu_error_percent,policy_version,recorded_at_ms
             FROM policy_prediction_errors ORDER BY recorded_at_ms DESC,job_id LIMIT ?1",
        )?
        .query_map([limit], error)?
        .collect::<Result<Vec<_>, _>>()?;
    let reply = LearningStats {
        schema_version: SCHEMA_VERSION,
        learning_enabled: gate.learning_enabled,
        signatures,
        prediction_errors,
    };
    // The reply must fit the bounded read the CLI decodes.
    let json = serde_json::to_value(&reply).map_err(|_| JobError::StorageFailure)?;
    arc_ipc::learning::decode_learning_stats(&json).map_err(|_| JobError::StorageFailure)
}
