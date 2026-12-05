//! Rows of `policy_learning_stats` and `policy_prediction_errors` (Lane A,
//! migration 0018). Parameterized statements only; a signature key is
//! `WorkloadSignature::key`, never a path, command or vendor.
use crate::jobs::{JobError, JobResult};
use arc_policy::learning::{
    class_tag, cost_model::CostStats, FallbackReason, LearnedEvidence, PolicyTuning,
    WorkloadSignature, LEARNING_POLICY_VERSION,
};
use rusqlite::{params, Connection, OptionalExtension};

/// One signature's stored statistics.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StatsRow {
    pub key: String,
    pub stats: CostStats,
    pub fallback_reason: Option<FallbackReason>,
    pub fallback_at_ms: Option<u64>,
}

pub(crate) fn fallback_tag(reason: FallbackReason) -> JobResult<String> {
    serde_json::to_value(reason)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .ok_or(JobError::StorageFailure)
}

pub(crate) fn parse_fallback(tag: Option<String>) -> JobResult<Option<FallbackReason>> {
    tag.map(|tag| {
        serde_json::from_value(serde_json::Value::String(tag)).map_err(|_| JobError::StorageFailure)
    })
    .transpose()
}

fn to_u64(value: Option<i64>) -> JobResult<Option<u64>> {
    value
        .map(|v| u64::try_from(v).map_err(|_| JobError::StorageFailure))
        .transpose()
}

pub(crate) fn load(connection: &Connection, key: &str) -> JobResult<Option<StatsRow>> {
    let row = connection
        .query_row(
            "SELECT sample_count,ewma_cpu_core_seconds,ewma_peak_rss_bytes,ewma_duration_ms,
                    rss_histogram_json,fallback_reason,fallback_at_ms
             FROM policy_learning_stats WHERE signature_key=?1",
            [key],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<f64>>(1)?,
                    r.get::<_, Option<f64>>(2)?,
                    r.get::<_, Option<f64>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                ))
            },
        )
        .optional()?;
    let Some((count, cpu, rss, duration, histogram, fallback, fallback_at)) = row else {
        return Ok(None);
    };
    let histogram: Vec<u64> =
        serde_json::from_str(&histogram).map_err(|_| JobError::StorageFailure)?;
    Ok(Some(StatsRow {
        key: key.to_owned(),
        stats: CostStats {
            sample_count: u64::try_from(count).map_err(|_| JobError::StorageFailure)?,
            ewma_cpu_core_seconds: cpu,
            ewma_peak_rss_bytes: rss,
            ewma_duration_ms: duration,
            histogram,
        },
        fallback_reason: parse_fallback(fallback)?,
        fallback_at_ms: to_u64(fallback_at)?,
    }))
}

/// Insert or replace one signature's statistics.
pub(crate) fn save(
    connection: &Connection,
    signature: &WorkloadSignature,
    row: &StatsRow,
    tuning: &PolicyTuning,
    now_ms: u64,
) -> JobResult<()> {
    let stats = &row.stats;
    let histogram =
        serde_json::to_string(&stats.histogram).map_err(|_| JobError::StorageFailure)?;
    let finite = |v: Option<f64>| v.filter(|v| v.is_finite() && *v >= 0.0);
    let count = i64::try_from(stats.sample_count).map_err(|_| JobError::StorageFailure)?;
    let p95 = stats
        .p95_bytes(tuning)
        .map(|v| i64::try_from(v).unwrap_or(i64::MAX));
    connection.execute(
        "INSERT INTO policy_learning_stats(signature_key,job_class,tool_family,project_key,os_arch,
           sample_count,ewma_cpu_core_seconds,ewma_peak_rss_bytes,ewma_duration_ms,
           rss_histogram_json,p95_peak_rss_bytes,confidence,fallback_reason,fallback_at_ms,
           policy_version,updated_at_ms)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
         ON CONFLICT(signature_key) DO UPDATE SET sample_count=excluded.sample_count,
           ewma_cpu_core_seconds=excluded.ewma_cpu_core_seconds,
           ewma_peak_rss_bytes=excluded.ewma_peak_rss_bytes,
           ewma_duration_ms=excluded.ewma_duration_ms,
           rss_histogram_json=excluded.rss_histogram_json,
           p95_peak_rss_bytes=excluded.p95_peak_rss_bytes,confidence=excluded.confidence,
           fallback_reason=excluded.fallback_reason,fallback_at_ms=excluded.fallback_at_ms,
           policy_version=excluded.policy_version,updated_at_ms=excluded.updated_at_ms",
        params![
            row.key,
            class_tag(signature.class),
            signature.tool_family.as_str(),
            signature.project_key,
            signature.os_arch,
            count,
            finite(stats.ewma_cpu_core_seconds),
            finite(stats.ewma_peak_rss_bytes),
            finite(stats.ewma_duration_ms),
            histogram,
            p95,
            stats.confidence(tuning),
            row.fallback_reason.map(fallback_tag).transpose()?,
            row.fallback_at_ms.map(|v| v as i64),
            LEARNING_POLICY_VERSION,
            now_ms as i64,
        ],
    )?;
    Ok(())
}

/// The oldest signature currently in fallback, if any: while one is, every
/// learned estimate returns to the static L0 reservation (SRS 11.7 step 6).
pub(crate) fn active_fallback(
    connection: &Connection,
) -> JobResult<Option<(String, FallbackReason)>> {
    let row: Option<(String, String)> = connection
        .query_row(
            "SELECT signature_key,fallback_reason FROM policy_learning_stats
             WHERE fallback_reason IS NOT NULL ORDER BY fallback_at_ms,signature_key LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    row.map(|(key, tag)| {
        Ok((
            key,
            parse_fallback(Some(tag))?.ok_or(JobError::StorageFailure)?,
        ))
    })
    .transpose()
}

/// Completed jobs with measurable peak RSS, recorded at or after `since_ms`.
pub(crate) fn errors_with_peak_since(
    connection: &Connection,
    key: &str,
    since_ms: u64,
) -> JobResult<u64> {
    let n: i64 = connection.query_row(
        "SELECT count(*) FROM policy_prediction_errors
         WHERE signature_key=?1 AND recorded_at_ms>=?2 AND actual_peak_rss_bytes IS NOT NULL",
        params![key, since_ms as i64],
        |r| r.get(0),
    )?;
    u64::try_from(n).map_err(|_| JobError::StorageFailure)
}

/// Evidence of `row` (sample count, confidence, EWMA and P95 estimates).
pub(crate) fn evidence(
    key: &str,
    row: Option<&StatsRow>,
    tuning: &PolicyTuning,
) -> LearnedEvidence {
    let mut evidence = LearnedEvidence::new(key);
    if let Some(row) = row {
        let stats = &row.stats;
        evidence.sample_count = stats.sample_count;
        evidence.confidence_permille = stats.confidence_permille(tuning);
        evidence.estimate_memory_bytes = stats
            .ewma_peak_rss_bytes
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| v.round() as u64);
        evidence.p95_memory_bytes = stats.p95_bytes(tuning);
        evidence.estimate_cpu_millis = stats.cpu_millis();
        evidence.fallback_reason = row.fallback_reason;
    }
    evidence
}

/// The per-job `policy.prediction.error` row (MET-028).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ErrorRow {
    pub job_id: String,
    pub signature_key: String,
    pub learned: bool,
    pub predicted_peak_rss_bytes: Option<u64>,
    pub actual_peak_rss_bytes: Option<u64>,
    pub predicted_cpu_core_seconds: Option<f64>,
    pub actual_cpu_core_seconds: Option<f64>,
}

impl ErrorRow {
    /// Actual minus predicted, in bytes.
    pub fn rss_error_bytes(&self) -> Option<i64> {
        let (p, a) = (self.predicted_peak_rss_bytes?, self.actual_peak_rss_bytes?);
        Some(i128::from(a) - i128::from(p))
            .map(|d| d.clamp(i64::MIN.into(), i64::MAX.into()) as i64)
    }
    /// Actual minus predicted, in percent of the prediction.
    pub fn rss_error_percent(&self) -> Option<f64> {
        let p = self.predicted_peak_rss_bytes.filter(|p| *p > 0)? as f64;
        Some((self.actual_peak_rss_bytes? as f64 - p) / p * 100.0)
    }
    pub fn cpu_error_percent(&self) -> Option<f64> {
        let p = self.predicted_cpu_core_seconds.filter(|p| *p > 0.0)?;
        let a = self.actual_cpu_core_seconds?;
        Some((a - p) / p * 100.0).filter(|v| v.is_finite())
    }
}

pub(crate) fn has_error(connection: &Connection, job_id: &str) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM policy_prediction_errors WHERE job_id=?1)",
        [job_id],
        |r| r.get(0),
    )?)
}

pub(crate) fn insert_error(connection: &Connection, row: &ErrorRow, now_ms: u64) -> JobResult<()> {
    let bytes = |v: Option<u64>| v.map(|v| i64::try_from(v).unwrap_or(i64::MAX));
    let finite = |v: Option<f64>| v.filter(|v| v.is_finite() && *v >= 0.0);
    connection.execute(
        "INSERT INTO policy_prediction_errors(job_id,signature_key,basis,predicted_peak_rss_bytes,
           actual_peak_rss_bytes,rss_error_bytes,rss_error_percent,predicted_cpu_core_seconds,
           actual_cpu_core_seconds,cpu_error_percent,policy_version,recorded_at_ms)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12) ON CONFLICT(job_id) DO NOTHING",
        params![
            row.job_id,
            row.signature_key,
            if row.learned { "learned" } else { "static" },
            bytes(row.predicted_peak_rss_bytes),
            bytes(row.actual_peak_rss_bytes),
            row.rss_error_bytes(),
            row.rss_error_percent().filter(|v| v.is_finite()),
            finite(row.predicted_cpu_core_seconds),
            finite(row.actual_cpu_core_seconds),
            row.cpu_error_percent(),
            LEARNING_POLICY_VERSION,
            now_ms as i64,
        ],
    )?;
    Ok(())
}
