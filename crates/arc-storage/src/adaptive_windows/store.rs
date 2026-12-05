//! SQL of `policy_adaptive_windows` and `policy_job_observations` (Lane B).
//! Every value is bound; nothing is interpolated.
use crate::jobs::{JobError, JobResult};
use arc_core::meter::MemoryPressure;
use arc_policy::learning::{
    adaptive::{severity, Direction, Run, Window},
    class_tag, FallbackReason, HostProfile, LearningReason, WorkloadSignature,
    LEARNING_POLICY_VERSION,
};
use rusqlite::{params, Connection, OptionalExtension, Row as SqlRow};

/// Terminal jobs: a run counts once its job has left RUNNING.
const TERMINAL: &str =
    "j.finished_at IS NOT NULL AND j.state NOT IN ('REGISTERED','LAUNCHING','RUNNING')";
/// Observation rows of terminal jobs kept per signature.
const KEPT_OBSERVATIONS: i64 = 512;
/// Recent clean solo runs averaged for the throughput baseline.
const BASELINE_RUNS: i64 = 64;
/// Bit 52 of the observation timestamp records completion consumption. Meter
/// timestamps are u64 nanoseconds converted to milliseconds, so every sample
/// time fits below this bit. Setting it preserves the original sample time and
/// stays within the schema's 53-bit integer range.
const COMPLETION_CONSUMED: i64 = 1 << 52;

/// One stored window row.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    pub signature: String,
    pub class: String,
    pub size: u32,
    pub l0_bound: u32,
    pub version: u64,
    pub previous_window: Option<u32>,
    pub previous_failure_rate: Option<f64>,
    pub previous_swap_growth_bytes: Option<i64>,
    pub recent_failure_rate: Option<f64>,
    pub recent_swap_growth_bytes: Option<i64>,
    pub last_reason: Option<LearningReason>,
    pub fallback: Option<FallbackReason>,
    pub last_change_at_ms: Option<u64>,
    pub policy_version: String,
    pub updated_at_ms: u64,
    /// The host profile the window was learned on (POL-014); `None` before
    /// schema 19 or when the daemon could not read one.
    pub host: Option<HostProfile>,
}

impl Stored {
    pub fn window(&self, static_window: u32) -> Window {
        Window {
            size: self.size,
            l0_bound: self.l0_bound,
            static_window,
            last_change_at_ms: self.last_change_at_ms,
            last_reason: self.last_reason,
            fallback: self.fallback,
            previous_failure_rate: self.previous_failure_rate,
            previous_swap_growth_bytes: self.previous_swap_growth_bytes,
        }
    }
}

fn tag<T: serde::Serialize>(value: T) -> JobResult<String> {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => Ok(text),
        _ => Err(JobError::StorageFailure),
    }
}

fn parse<T: serde::de::DeserializeOwned>(text: Option<String>) -> Option<T> {
    text.and_then(|text| serde_json::from_value(serde_json::Value::String(text)).ok())
}

fn unsigned(value: Option<i64>) -> Option<u64> {
    value.and_then(|v| u64::try_from(v).ok())
}

fn window_size(value: i64) -> rusqlite::Result<u32> {
    u32::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(0, value))
}

const COLUMNS: &str = "signature_key,job_class,window_size,l0_bound,version,previous_window,
    previous_failure_rate,previous_swap_growth_bytes,recent_failure_rate,recent_swap_growth_bytes,
    last_reason,fallback_reason,last_change_at_ms,policy_version,updated_at_ms,
    host_logical_cores,host_memory_bytes";

/// A stored host profile: both columns or neither.
pub(crate) fn host(cores: Option<i64>, memory: Option<i64>) -> Option<HostProfile> {
    let profile = HostProfile {
        logical_cores: u32::try_from(cores?).ok()?,
        memory_bytes: u64::try_from(memory?).ok()?,
    };
    profile.is_valid().then_some(profile)
}

/// The bound columns of a host profile.
pub(crate) fn host_columns(host: Option<HostProfile>) -> (Option<i64>, Option<i64>) {
    match host {
        Some(p) => (
            Some(i64::from(p.logical_cores)),
            i64::try_from(p.memory_bytes).ok(),
        ),
        None => (None, None),
    }
}

fn stored(row: &SqlRow<'_>) -> rusqlite::Result<Stored> {
    Ok(Stored {
        signature: row.get(0)?,
        class: row.get(1)?,
        size: window_size(row.get(2)?)?,
        l0_bound: window_size(row.get(3)?)?,
        version: u64::try_from(row.get::<_, i64>(4)?).unwrap_or(1),
        previous_window: row
            .get::<_, Option<i64>>(5)?
            .and_then(|v| u32::try_from(v).ok()),
        previous_failure_rate: row.get(6)?,
        previous_swap_growth_bytes: row.get(7)?,
        recent_failure_rate: row.get(8)?,
        recent_swap_growth_bytes: row.get(9)?,
        last_reason: parse(row.get(10)?),
        fallback: parse(row.get(11)?),
        last_change_at_ms: unsigned(row.get(12)?),
        policy_version: row.get(13)?,
        updated_at_ms: unsigned(row.get(14)?).unwrap_or(0),
        host: host(row.get(15)?, row.get(16)?),
    })
}

pub fn load(connection: &Connection, signature: &str) -> JobResult<Option<Stored>> {
    Ok(connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM policy_adaptive_windows WHERE signature_key=?1"),
            [signature],
            stored,
        )
        .optional()?)
}

/// Every stored window, most recently updated first.
pub fn list(connection: &Connection, limit: usize) -> JobResult<Vec<Stored>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {COLUMNS} FROM policy_adaptive_windows
         ORDER BY updated_at_ms DESC, signature_key LIMIT ?1"
    ))?;
    let rows = statement.query_map([i64::try_from(limit).unwrap_or(i64::MAX)], stored)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The signature's window row, created at its static window on first
/// admission; the L0 bound follows the frozen static policy of this daemon.
pub fn ensure(
    connection: &Connection,
    signature: &WorkloadSignature,
    static_window: u32,
    l0_bound: u32,
    now_ms: u64,
) -> JobResult<Stored> {
    let key = signature.key();
    connection.execute(
        "INSERT INTO policy_adaptive_windows(signature_key,job_class,window_size,l0_bound,version,
           policy_version,updated_at_ms,host_logical_cores,host_memory_bytes)
         VALUES(?1,?2,?3,?4,1,?5,?6,?7,?8)
         ON CONFLICT(signature_key) DO UPDATE SET l0_bound=excluded.l0_bound,
           window_size=min(window_size,excluded.l0_bound)
         WHERE l0_bound<>excluded.l0_bound",
        params![
            key,
            class_tag(signature.class),
            static_window.min(l0_bound),
            l0_bound,
            LEARNING_POLICY_VERSION,
            now_ms as i64,
            host_columns(crate::learning::host_profile()).0,
            host_columns(crate::learning::host_profile()).1,
        ],
    )?;
    load(connection, &key)?.ok_or(JobError::StorageFailure)
}

/// A window change (one step or the return to L0), in the hook's transaction.
/// The old window's recent rates become the baseline for the new version.
pub fn change(
    connection: &Connection,
    before: &Stored,
    size: u32,
    reason: LearningReason,
    fallback: Option<FallbackReason>,
    now_ms: u64,
) -> JobResult<()> {
    let updated = connection.execute(
        "UPDATE policy_adaptive_windows SET window_size=?2,version=version+1,previous_window=?3,
           previous_failure_rate=?4,previous_swap_growth_bytes=?5,last_reason=?6,
           fallback_reason=?7,last_change_at_ms=?8,pending_direction=NULL,pending_count=0,
           policy_version=?9,updated_at_ms=?8,
           host_logical_cores=coalesce(?11,host_logical_cores),
           host_memory_bytes=coalesce(?12,host_memory_bytes)
         WHERE signature_key=?1 AND version=?10",
        params![
            before.signature,
            size,
            before.size,
            before.recent_failure_rate,
            before.recent_swap_growth_bytes,
            tag(reason)?,
            fallback.map(tag).transpose()?,
            now_ms as i64,
            LEARNING_POLICY_VERSION,
            before.version as i64,
            host_columns(crate::learning::host_profile()).0,
            host_columns(crate::learning::host_profile()).1,
        ],
    )?;
    (updated == 1).then_some(()).ok_or(JobError::Conflict)
}

/// A window set by a rollback (POL-012) or a host-profile rebase (POL-014),
/// not by a learned step: the last reason and fallback stay; the rate limit
/// restarts at `now_ms`; `host` becomes the row's profile.
pub fn set(
    connection: &Connection,
    before: &Stored,
    size: u32,
    host: Option<HostProfile>,
    now_ms: u64,
) -> JobResult<()> {
    let (cores, memory) = host_columns(host);
    let updated = connection.execute(
        "UPDATE policy_adaptive_windows SET window_size=?2,version=version+1,previous_window=?3,
           previous_failure_rate=?4,previous_swap_growth_bytes=?5,last_change_at_ms=?6,
           pending_direction=NULL,pending_count=0,updated_at_ms=max(updated_at_ms,?6),
           host_logical_cores=?7,host_memory_bytes=?8
         WHERE signature_key=?1 AND version=?9 AND ?2 BETWEEN 1 AND l0_bound",
        params![
            before.signature,
            size,
            before.size,
            before.recent_failure_rate,
            before.recent_swap_growth_bytes,
            now_ms as i64,
            cores,
            memory,
            before.version as i64,
        ],
    )?;
    (updated == 1).then_some(()).ok_or(JobError::Conflict)
}

/// The assessment without a change: recent rates and the pending streak.
pub fn note(
    connection: &Connection,
    signature: &str,
    failure_rate: Option<f64>,
    swap_growth: Option<i64>,
    pending: Option<(Direction, u32)>,
    now_ms: u64,
) -> JobResult<()> {
    connection.execute(
        "UPDATE policy_adaptive_windows SET recent_failure_rate=?2,recent_swap_growth_bytes=?3,
           pending_direction=?4,pending_count=?5,updated_at_ms=max(updated_at_ms,?6)
         WHERE signature_key=?1",
        params![
            signature,
            failure_rate,
            swap_growth,
            pending.map(|(direction, _)| direction.as_str()),
            pending.map_or(0, |(_, count)| count),
            now_ms as i64
        ],
    )?;
    Ok(())
}

pub fn pressure_tag(pressure: MemoryPressure) -> &'static str {
    match pressure {
        MemoryPressure::Normal => "normal",
        MemoryPressure::Warning => "warning",
        MemoryPressure::Critical => "critical",
    }
}

/// RUNNING jobs whose signature is `signature` (the sampled job included).
pub fn overlap(connection: &Connection, signature: &WorkloadSignature) -> JobResult<u32> {
    let ids: Vec<String> = connection
        .prepare(
            "SELECT id FROM jobs WHERE state='RUNNING' AND job_class=?1 AND project_key IS ?2
             ORDER BY id LIMIT 256",
        )?
        .query_map(
            params![class_tag(signature.class), signature.project_key],
            |row| row.get(0),
        )?
        .collect::<Result<_, _>>()?;
    let mut count = 0u32;
    for id in ids {
        let Ok(id) = arc_ipc::jobs::JobId::try_from(id) else {
            continue;
        };
        let Some(job) = crate::jobs::get(connection, &id)? else {
            continue;
        };
        if crate::learning::signature(connection, &job)?.as_ref() == Some(signature) {
            count += 1;
        }
    }
    Ok(count.max(1))
}

/// Fold one running sample into the job's observation row.
pub fn observe(
    connection: &Connection,
    job_id: &str,
    signature: &str,
    swap: Option<u64>,
    pressure: Option<MemoryPressure>,
    overlap: u32,
    now_ms: u64,
) -> JobResult<()> {
    let swap = swap.and_then(|v| i64::try_from(v).ok());
    let now_ms = i64::try_from(now_ms)
        .ok()
        .filter(|&now_ms| now_ms < COMPLETION_CONSUMED)
        .ok_or(JobError::InvalidRequest)?;
    let stored: Option<Option<String>> = connection
        .query_row(
            "SELECT max_pressure FROM policy_job_observations WHERE job_id=?1",
            [job_id],
            |row| row.get(0),
        )
        .optional()?;
    let previous = stored
        .flatten()
        .and_then(|text| parse::<MemoryPressure>(Some(text)));
    let highest = if severity(pressure) > severity(previous) {
        pressure
    } else {
        previous
    };
    connection.execute(
        "INSERT INTO policy_job_observations(job_id,signature_key,samples,first_swap_used_bytes,
           max_swap_used_bytes,max_pressure,max_overlap,updated_at_ms)
         VALUES(?1,?2,1,?3,?3,?4,?5,?6)
         ON CONFLICT(job_id) DO UPDATE SET samples=samples+1,
           first_swap_used_bytes=coalesce(first_swap_used_bytes,excluded.first_swap_used_bytes),
           max_swap_used_bytes=CASE WHEN max_swap_used_bytes IS NULL
             OR excluded.max_swap_used_bytes>max_swap_used_bytes
             THEN coalesce(excluded.max_swap_used_bytes,max_swap_used_bytes)
             ELSE max_swap_used_bytes END,
           max_pressure=excluded.max_pressure,
           max_overlap=max(max_overlap,excluded.max_overlap),
           updated_at_ms=excluded.updated_at_ms
         WHERE (updated_at_ms & ?7)=0",
        params![
            job_id,
            signature,
            swap,
            highest.map(pressure_tag),
            overlap,
            now_ms,
            COMPLETION_CONSUMED,
        ],
    )?;
    Ok(())
}

/// Claim a terminal observation in the learning savepoint, returning the start
/// time used to decide which window version it belongs to.
/// A preexisting unmarked row can be claimed on its first eligible callback.
pub fn consume_completion(
    connection: &Connection,
    job_id: &str,
    signature: &str,
) -> JobResult<Option<i64>> {
    Ok(connection
        .query_row(
            &format!(
                "UPDATE policy_job_observations SET updated_at_ms=updated_at_ms | ?3
                 WHERE job_id=?1 AND signature_key=?2 AND (updated_at_ms & ?3)=0
                   AND EXISTS (SELECT 1 FROM jobs j WHERE j.id=?1 AND {TERMINAL})
                 RETURNING (SELECT coalesce(j.started_at,j.created_at) FROM jobs j WHERE j.id=?1)"
            ),
            params![job_id, signature, COMPLETION_CONSUMED],
            |row| row.get(0),
        )
        .optional()?)
}

/// Completed observed runs of the signature.
pub fn sample_count(connection: &Connection, signature: &str) -> JobResult<u64> {
    let count: i64 = connection.query_row(
        &format!(
            "SELECT count(*) FROM policy_job_observations o JOIN jobs j ON j.id=o.job_id
             WHERE o.signature_key=?1 AND {TERMINAL}"
        ),
        [signature],
        |row| row.get(0),
    )?;
    Ok(u64::try_from(count).unwrap_or(0))
}

/// Completed observed runs that started after `since_ms`, newest first.
pub fn recent_runs(
    connection: &Connection,
    signature: &str,
    since_ms: Option<u64>,
    limit: u32,
) -> JobResult<Vec<Run>> {
    let mut statement = connection.prepare(&format!(
        "SELECT o.max_overlap,o.max_pressure,o.first_swap_used_bytes,o.max_swap_used_bytes,
           j.state,coalesce(j.started_at,j.created_at),j.finished_at
         FROM policy_job_observations o JOIN jobs j ON j.id=o.job_id
         WHERE o.signature_key=?1 AND {TERMINAL}
           AND (?2 IS NULL OR coalesce(j.started_at,j.created_at)>?2)
         ORDER BY j.finished_at DESC,o.job_id DESC LIMIT ?3"
    ))?;
    let rows = statement.query_map(
        params![signature, since_ms.map(|v| v as i64), limit],
        |row| {
            let first: Option<i64> = row.get(2)?;
            let max: Option<i64> = row.get(3)?;
            let started: Option<i64> = row.get(5)?;
            let finished: Option<i64> = row.get(6)?;
            Ok(Run {
                overlap: u32::try_from(row.get::<_, i64>(0)?).unwrap_or(u32::MAX),
                max_pressure: parse(row.get(1)?),
                swap_growth_bytes: first.zip(max).map(|(a, b)| b.saturating_sub(a)),
                succeeded: row.get::<_, String>(4)? == "SUCCEEDED",
                duration_ms: started
                    .zip(finished)
                    .and_then(|(a, b)| u64::try_from(b.saturating_sub(a)).ok()),
            })
        },
    )?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Mean duration of the signature's recent clean runs that ran alone.
pub fn solo_baseline(connection: &Connection, signature: &str) -> JobResult<Option<u64>> {
    let mean: Option<f64> = connection.query_row(
        &format!(
            "SELECT avg(d) FROM (SELECT j.finished_at-coalesce(j.started_at,j.created_at) AS d
             FROM policy_job_observations o JOIN jobs j ON j.id=o.job_id
             WHERE o.signature_key=?1 AND {TERMINAL} AND j.state='SUCCEEDED'
               AND o.max_overlap<=1 AND coalesce(o.max_pressure,'normal')='normal'
             ORDER BY j.finished_at DESC LIMIT ?2) WHERE d>=0"
        ),
        params![signature, BASELINE_RUNS],
        |row| row.get(0),
    )?;
    Ok(mean.map(|m| m.round() as u64))
}

/// Keep the newest terminal observations of a signature.
pub fn prune(connection: &Connection, signature: &str) -> JobResult<()> {
    connection.execute(
        &format!(
            "DELETE FROM policy_job_observations WHERE job_id IN (
               SELECT o.job_id FROM policy_job_observations o JOIN jobs j ON j.id=o.job_id
               WHERE o.signature_key=?1 AND {TERMINAL}
               ORDER BY j.finished_at DESC,o.job_id DESC LIMIT -1 OFFSET ?2)"
        ),
        params![signature, KEPT_OBSERVATIONS],
    )?;
    Ok(())
}

/// Lane A's learned memory estimate of the signature, when it has one
/// (evidence only; never a decision input here).
pub fn estimates(
    connection: &Connection,
    signature: &str,
) -> JobResult<(Option<u64>, Option<u64>)> {
    Ok(connection
        .query_row(
            "SELECT ewma_peak_rss_bytes,p95_peak_rss_bytes FROM policy_learning_stats
             WHERE signature_key=?1",
            [signature],
            |row| {
                let ewma: Option<f64> = row.get(0)?;
                let p95: Option<i64> = row.get(1)?;
                Ok((ewma.map(|v| v.round() as u64), unsigned(p95)))
            },
        )
        .optional()?
        .unwrap_or((None, None)))
}

/// Short-job permits of `class` held now.
pub fn active(connection: &Connection, class: &str) -> JobResult<u32> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM permits p JOIN jobs j ON j.id=p.job_id
         WHERE p.state='ACTIVE' AND j.job_class=?1",
        [class],
        |row| row.get(0),
    )?;
    u32::try_from(count).map_err(|_| JobError::StorageFailure)
}
