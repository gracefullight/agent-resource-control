//! Fold a job's terminal measurements once, then refine its sampled CPU if
//! the authenticated Meter report arrives after the process tree.
use super::{admitted, repo};
use crate::{
    jobs::{JobError, JobResult},
    learning::{self, observe::Completion},
};
use arc_core::job_meter::JobMeterReport;
use arc_ipc::{jobs::JobSnapshot, meter::job_tree::ProcessTreeReport};
use arc_policy::learning::{
    cost_model::{CostStats, Observation},
    LearningReason, PolicyTuning, WorkloadSignature,
};
use rusqlite::{params, Connection, OptionalExtension};

#[cfg(test)]
mod tests;

/// A completed tree is usable even when the observer never submits waited
/// usage. If a native report already exists, combine its CPU with the tree.
pub fn on_completion(connection: &Connection, completion: &Completion<'_>) -> JobResult<()> {
    let id = completion.job.job_id.as_str();
    if !eligible(
        connection,
        id,
        completion.gate.learning_active(),
        completion.now_ms,
    )? {
        return Ok(());
    }
    let report = connection
        .query_row(
            "SELECT report_json FROM job_meter_summaries WHERE job_id=?1",
            [id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten()
        .map(|value| serde_json::from_str(&value).map_err(|_| JobError::StorageFailure))
        .transpose()?;
    if report.is_none() && repo::has_error(connection, id)? {
        return Ok(());
    }
    Terminal {
        job: completion.job,
        signature: completion.signature,
        tuning: completion.tuning,
        now_ms: completion.now_ms,
    }
    .ingest(connection, report.as_ref(), Some(completion.report))
}

/// The native report also covers jobs that finish before any tree sample.
/// Its writer calls this after accepting the report, inside a savepoint.
pub fn on_meter_report(
    connection: &Connection,
    job: &JobSnapshot,
    report: &JobMeterReport,
    now_ms: u64,
) -> JobResult<()> {
    let id = job.job_id.as_str();
    if !eligible(
        connection,
        id,
        learning::gate(connection)?.learning_active(),
        now_ms,
    )? {
        return Ok(());
    }
    let Some(signature) = learning::signature(connection, job)? else {
        return Ok(());
    };
    let tree = connection
        .query_row(
            "SELECT process_tree_json FROM job_meter_summaries WHERE job_id=?1",
            [id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten()
        .map(|value| serde_json::from_str(&value).map_err(|_| JobError::StorageFailure))
        .transpose()?;
    Terminal {
        job,
        signature: &signature,
        tuning: &learning::tuning(),
        now_ms,
    }
    .ingest(connection, Some(report), tree.as_ref())
}

fn eligible(connection: &Connection, job_id: &str, active: bool, now_ms: u64) -> JobResult<bool> {
    // The two terminal ingestion paths can straddle a switch change. A
    // private per-job gate receipt survives the restarts between them.
    if !active {
        record_terminal_disabled(connection, job_id, now_ms)?;
        return Ok(false);
    }
    Ok(!terminal_was_disabled(connection, job_id)?)
}

fn disabled_key(job_id: &str) -> String {
    format!("policy.learning.terminal-disabled.{job_id}")
}

/// Preserve the OFF gate for a terminal job across both learning hooks.
pub fn record_terminal_disabled(
    connection: &Connection,
    job_id: &str,
    now_ms: u64,
) -> JobResult<()> {
    connection.execute(
        "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at)
         VALUES(?1,0,0,'policy.learning.terminal.v1',?2) ON CONFLICT(key) DO NOTHING",
        params![disabled_key(job_id), now_ms as i64],
    )?;
    Ok(())
}

/// The job already reached a terminal learning hook while learning was OFF.
pub fn terminal_was_disabled(connection: &Connection, job_id: &str) -> JobResult<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM policy_states WHERE key=?1)",
        [disabled_key(job_id)],
        |row| row.get::<_, bool>(0),
    )?)
}

const DURATION_KEY_PREFIX: &str = "policy.learning.terminal-duration.";

fn observation(
    job: &JobSnapshot,
    report: Option<&JobMeterReport>,
    tree: Option<&ProcessTreeReport>,
) -> Observation {
    let unwaited = tree.and_then(|tree| tree.unwaited_cpu_core_seconds.value);
    let cpu = report
        .and_then(|report| report.cpu_core_seconds.total)
        .map(|waited| unwaited.map_or(waited, |unwaited| waited + unwaited))
        .or_else(|| tree.and_then(|tree| tree.cpu_core_seconds.value))
        .filter(|cpu| cpu.is_finite() && *cpu >= 0.0);
    let native_duration = report
        .and_then(|report| report.run_elapsed.seconds)
        .map(|seconds| (seconds * 1000.0).round() as u64);
    let duration =
        native_duration.or_else(|| job.completed_at_ms?.checked_sub(job.launch_claimed_at_ms?));
    Observation {
        cpu_core_seconds: cpu,
        peak_rss_bytes: tree.and_then(|tree| tree.memory_peak_bytes.value),
        duration_ms: duration,
    }
}

struct Terminal<'a> {
    job: &'a JobSnapshot,
    signature: &'a WorkloadSignature,
    tuning: &'a PolicyTuning,
    now_ms: u64,
}

impl Terminal<'_> {
    fn ingest(
        &self,
        connection: &Connection,
        report: Option<&JobMeterReport>,
        tree: Option<&ProcessTreeReport>,
    ) -> JobResult<()> {
        let job_id = self.job.job_id.as_str();
        let observation = observation(self.job, report, tree);
        let key = self.signature.key();
        if let Some(error) = recorded_error(connection, job_id)? {
            if error.signature_key == key {
                return self.reconcile(connection, error, observation, report.is_some());
            }
            return Ok(());
        }
        let facts = admitted::admitted(connection, job_id)?;
        if facts.learning_disabled {
            return Ok(());
        }
        let mut row = repo::load(connection, &key)?.unwrap_or_else(|| repo::StatsRow {
            key: key.clone(),
            stats: CostStats::empty(self.tuning),
            fallback_reason: None,
            fallback_at_ms: None,
        });
        repo::insert_error(
            connection,
            &repo::ErrorRow {
                job_id: job_id.to_owned(),
                signature_key: key,
                learned: facts.learned,
                predicted_peak_rss_bytes: facts.predicted_memory_bytes,
                actual_peak_rss_bytes: observation.peak_rss_bytes,
                predicted_cpu_core_seconds: facts.predicted_cpu_core_seconds,
                actual_cpu_core_seconds: observation.cpu_core_seconds,
            },
            self.now_ms,
        )?;
        self.record_duration(connection, observation.duration_ms, report.is_some())?;
        let before = row.stats.clone();
        row.stats.fold(observation, self.tuning);
        self.save(
            connection,
            row,
            &before,
            observation.peak_rss_bytes.is_some(),
        )
    }

    fn record_duration(
        &self,
        connection: &Connection,
        duration_ms: Option<u64>,
        finalized: bool,
    ) -> JobResult<()> {
        // The numeric input stays with the learning history when Meter
        // retention removes the report that supplied it.
        connection.execute(
            "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at,state_json)
             VALUES(?1,1,0,'policy.learning.terminal.v1',?2,json_object('duration_ms',?3,'finalized',?4))
             ON CONFLICT(key) DO UPDATE SET updated_at=excluded.updated_at,state_json=excluded.state_json",
            params![
                format!("{DURATION_KEY_PREFIX}{}", self.job.job_id.as_str()),
                self.now_ms as i64,
                duration_ms.map(|duration| duration as i64),
                finalized,
            ],
        )?;
        Ok(())
    }

    fn reconcile(
        &self,
        connection: &Connection,
        mut error: repo::ErrorRow,
        observation: Observation,
        has_native_report: bool,
    ) -> JobResult<()> {
        let new_cpu = observation
            .cpu_core_seconds
            .filter(|cpu| Some(*cpu) != error.actual_cpu_core_seconds);
        let new_peak = observation
            .peak_rss_bytes
            .filter(|_| error.actual_peak_rss_bytes.is_none());
        let staged_duration: Option<Option<i64>> = if has_native_report {
            connection
                .query_row(
                    "SELECT json_extract(state_json,'$.duration_ms') FROM policy_states
                     WHERE key=?1 AND COALESCE(json_extract(state_json,'$.finalized'),0)=0",
                    [format!("{DURATION_KEY_PREFIX}{}", error.job_id)],
                    |row| row.get(0),
                )
                .optional()?
        } else {
            None
        };
        let duration_change = if let Some(previous) = staged_duration {
            let previous = previous.and_then(|duration| u64::try_from(duration).ok());
            let measured = observation.duration_ms.or(previous);
            self.record_duration(connection, measured, true)?;
            measured
                .filter(|duration| Some(*duration) != previous)
                .map(|duration| (previous.map(|value| value as f64), duration as f64))
        } else {
            None
        };
        if new_cpu.is_none() && new_peak.is_none() && duration_change.is_none() {
            return Ok(());
        }
        let mut row =
            repo::load(connection, &error.signature_key)?.ok_or(JobError::StorageFailure)?;
        let before = row.stats.clone();
        let old_cpu = error.actual_cpu_core_seconds;
        error.actual_cpu_core_seconds = new_cpu.or(old_cpu);
        error.actual_peak_rss_bytes = new_peak.or(error.actual_peak_rss_bytes);
        if new_cpu.is_some() || new_peak.is_some() {
            update_actual(connection, &error)?;
        }
        if let Some(cpu) = new_cpu {
            row.stats.ewma_cpu_core_seconds = Some(reconciled_ewma(
                connection,
                &error,
                Metric::Cpu,
                (old_cpu, cpu),
                before.ewma_cpu_core_seconds,
                self.tuning,
            )?);
        }
        if let Some(duration) = duration_change {
            row.stats.ewma_duration_ms = Some(reconciled_ewma(
                connection,
                &error,
                Metric::Duration,
                duration,
                before.ewma_duration_ms,
                self.tuning,
            )?);
        }
        row.stats.fold(
            Observation {
                peak_rss_bytes: new_peak,
                ..Observation::default()
            },
            self.tuning,
        );
        if row.stats == before {
            return Ok(());
        }
        self.save(connection, row, &before, new_peak.is_some())
    }

    fn save(
        &self,
        connection: &Connection,
        mut row: repo::StatsRow,
        before: &CostStats,
        peak_recorded: bool,
    ) -> JobResult<()> {
        if let Some(since) = row.fallback_at_ms.filter(|_| peak_recorded) {
            // Recovery needs measured peaks from the signature that underpredicted.
            if repo::errors_with_peak_since(connection, &row.key, since)?
                >= u64::from(self.tuning.min_samples)
            {
                row.fallback_reason = None;
                row.fallback_at_ms = None;
            }
        }
        repo::save(connection, self.signature, &row, self.tuning, self.now_ms)?;
        let mut evidence = repo::evidence(&row.key, Some(&row), self.tuning);
        evidence.reservation_memory_before_bytes = before.memory_estimate_bytes(self.tuning);
        evidence.reservation_memory_after_bytes = row.stats.memory_estimate_bytes(self.tuning);
        evidence.reservation_cpu_before_millis = before.cpu_millis();
        evidence.reservation_cpu_after_millis = row.stats.cpu_millis();
        learning::audit(
            connection,
            LearningReason::LearnedEstimate,
            &evidence,
            self.now_ms,
        )
    }
}

fn recorded_error(connection: &Connection, job_id: &str) -> JobResult<Option<repo::ErrorRow>> {
    let bytes = |row: &rusqlite::Row<'_>, index| -> rusqlite::Result<Option<u64>> {
        Ok(row
            .get::<_, Option<i64>>(index)?
            .and_then(|value| u64::try_from(value).ok()))
    };
    Ok(connection
        .query_row(
            "SELECT signature_key,basis='learned',predicted_peak_rss_bytes,actual_peak_rss_bytes,
                    predicted_cpu_core_seconds,actual_cpu_core_seconds
             FROM policy_prediction_errors WHERE job_id=?1",
            [job_id],
            |row| {
                Ok(repo::ErrorRow {
                    job_id: job_id.to_owned(),
                    signature_key: row.get(0)?,
                    learned: row.get(1)?,
                    predicted_peak_rss_bytes: bytes(row, 2)?,
                    actual_peak_rss_bytes: bytes(row, 3)?,
                    predicted_cpu_core_seconds: row.get(4)?,
                    actual_cpu_core_seconds: row.get(5)?,
                })
            },
        )
        .optional()?)
}

fn update_actual(connection: &Connection, error: &repo::ErrorRow) -> JobResult<()> {
    connection.execute(
        "UPDATE policy_prediction_errors SET actual_cpu_core_seconds=?2,cpu_error_percent=?3,
            actual_peak_rss_bytes=?4,rss_error_bytes=?5,rss_error_percent=?6 WHERE job_id=?1",
        params![
            error.job_id,
            error.actual_cpu_core_seconds,
            error.cpu_error_percent(),
            error
                .actual_peak_rss_bytes
                .map(|value| value.min(i64::MAX as u64) as i64),
            error.rss_error_bytes(),
            error.rss_error_percent().filter(|value| value.is_finite()),
        ],
    )?;
    Ok(())
}

enum Metric {
    Cpu,
    Duration,
}

impl Metric {
    fn fold_history(self) -> String {
        let (value, joins) = match self {
            Self::Cpu => ("e.actual_cpu_core_seconds", String::new()),
            // Rows recorded before duration receipts still use their available
            // Meter or lifecycle data.
            Self::Duration => (
                "CASE WHEN w.key IS NOT NULL THEN json_extract(w.state_json,'$.duration_ms')
                 ELSE COALESCE(ROUND(json_extract(m.report_json,'$.run_elapsed.seconds')*1000.0),
                   CASE WHEN j.finished_at>=l.launch_claimed_at_ms
                        THEN j.finished_at-l.launch_claimed_at_ms END) END",
                format!(
                    "LEFT JOIN policy_states w ON w.key='{DURATION_KEY_PREFIX}' || e.job_id
                     LEFT JOIN job_meter_summaries m ON m.job_id=e.job_id
                     LEFT JOIN jobs j ON j.id=e.job_id
                     LEFT JOIN job_lifecycle l ON l.job_id=e.job_id"
                ),
            ),
        };
        format!(
            "SELECT e.rowid AS position,
                    CASE WHEN e.job_id=?2 THEN ?3 ELSE {value} END AS value
             FROM policy_prediction_errors e {joins} WHERE e.signature_key=?1"
        )
    }
}

fn reconciled_ewma(
    connection: &Connection,
    error: &repo::ErrorRow,
    metric: Metric,
    measurement: (Option<f64>, f64),
    current: Option<f64>,
    tuning: &PolicyTuning,
) -> JobResult<f64> {
    let (previous, measured) = measurement;
    let Some(current) = current else {
        return Ok(measured);
    };
    let history = metric.fold_history();
    let values = params![error.signature_key, error.job_id, measured];
    let alpha = tuning.ewma_alpha;
    let Some(previous) = previous else {
        // Filling a missing measurement can change which job initialized the
        // EWMA. Replay just this metric in its original fold order.
        let mut statement = connection.prepare(&format!(
            "SELECT value FROM ({history}) WHERE value IS NOT NULL ORDER BY position"
        ))?;
        let values = statement.query_map(values, |row| row.get::<_, f64>(0))?;
        let mut ewma = None;
        for value in values {
            let value = value?;
            ewma = Some(ewma.map_or(value, |old| alpha * value + (1.0 - alpha) * old));
        }
        return ewma.ok_or(JobError::StorageFailure);
    };
    // Each later measured value multiplies this job's original weight by
    // 1 - alpha. A job that initialized the EWMA starts with weight 1.
    let (has_earlier, later): (bool, i64) = connection.query_row(
        &format!(
            "SELECT count(CASE WHEN past.position<current.rowid THEN 1 END)>0,
                    count(CASE WHEN past.position>current.rowid THEN 1 END)
             FROM ({history}) past CROSS JOIN policy_prediction_errors current
             WHERE current.job_id=?2 AND past.value IS NOT NULL"
        ),
        values,
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let weight = if has_earlier { alpha } else { 1.0 };
    let decay = (1.0 - alpha).powf(later as f64);
    Ok((current + (measured - previous) * weight * decay).max(0.0))
}
