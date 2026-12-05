//! Lane A (task-2a; TRF-010 item 2, POL-008): the foreground preference
//! (`traffic.foreground_priority`) and its learned headroom
//! (`policy_foreground_state`, scope `host`). The rules are
//! `arc_policy::learning::foreground`.
//!
//! - [`preference_active`]: the switch. ON (default) keeps the
//!   verified-foreground preference of `jobs::traffic::scheduling`; OFF
//!   stops it, so a verified foreground job takes its normal fair turn. An
//!   unverified signal never jumps the queue in either state (the
//!   scheduler's barrier, unchanged).
//! - [`headroom`]: while the switch and `learning.enabled` are ON, a job
//!   that is not verified foreground is decided with the learned headroom
//!   kept free (`foreground::keep_headroom`). Learning OFF uses the default
//!   (L0) headroom of 0. The headroom only ever lowers concurrency.
//! - [`on_completion`] / [`on_running_sample`]: the recorded verified
//!   foreground queue wait and host pressure, folded only while
//!   `learning.enabled` is ON (`learning::observe` gates both: frozen while
//!   OFF). Each headroom change is one `policy.changed` audit row with its
//!   evidence, in the same transaction as the stored state.
//!
//! Nothing here signals, stops or terminates a running job, and the Critical
//! memory hold runs before admission reaches [`headroom`].
use crate::jobs::{JobError, JobResult};
use crate::learning::{
    admission::Attempt,
    observe::{Completion, RunningSample},
};
use arc_core::meter::MemoryPressure;
use arc_ipc::{governor::GovernorSwitchKey, traffic::scheduling::ForegroundSignal};
use arc_policy::learning::{
    foreground::{self as rules, Change, ForegroundState, Observation, SCOPE},
    FallbackReason, LearnedEvidence, PolicyTuning, LEARNING_POLICY_VERSION,
};
use arc_traffic::Policy;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;

/// Whether the verified-foreground preference applies now
/// (`traffic.foreground_priority`, default ON).
pub fn preference_active(connection: &Connection) -> JobResult<bool> {
    Ok(super::state(connection, GovernorSwitchKey::ForegroundPriority)?.enabled)
}

/// The recorded terminal signal of `job_id`; `None` for an old client.
pub fn signal(connection: &Connection, job_id: &str) -> JobResult<Option<ForegroundSignal>> {
    let value: Option<String> = connection
        .query_row(
            "SELECT payload_redacted_json FROM audit_events WHERE id=?1 AND event_type='traffic.scheduling.v1' AND entity_id=?2",
            params![format!("traffic-scheduling-{job_id}"), job_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    value
        .map(|value| serde_json::from_str(&value).map_err(|_| JobError::StorageFailure))
        .transpose()
}

/// The policy `job_id` is decided under: its learned policy for this grant
/// attempt, with the learned foreground headroom kept unless the job is
/// verified foreground (see the module docs).
pub fn headroom(
    connection: &Connection,
    attempt: &Attempt,
    job_id: &str,
    static_policy: &Policy,
    _now_ms: u64,
) -> JobResult<Policy> {
    let policy = attempt.policy_of(connection, job_id, static_policy)?;
    if !super::gate(connection)?.learning_active() || !preference_active(connection)? {
        return Ok(policy);
    }
    let kept = load(connection)?.effective_permille(&super::tuning());
    if kept == 0 || signal(connection, job_id)? == Some(ForegroundSignal::Foreground) {
        return Ok(policy);
    }
    Ok(rules::keep_headroom(
        &policy,
        rules::kept(static_policy, kept),
    ))
}

/// A completed job's recorded queue wait: folded once per verified
/// foreground job.
pub fn on_completion(connection: &Connection, completion: &Completion<'_>) -> JobResult<()> {
    let id = completion.job.job_id.as_str();
    if signal(connection, id)? != Some(ForegroundSignal::Foreground) {
        return Ok(());
    }
    let wait: Option<Option<i64>> = connection
        .query_row(
            "SELECT p.reserved_at - j.queue_at FROM permits p JOIN jobs j ON j.id=p.job_id WHERE p.job_id=?1",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(Some(wait)) = wait else {
        return Ok(());
    };
    // The completion hook runs once per stored terminal report; the
    // receipt folds each job's wait exactly once.
    let first = connection.execute(
        "INSERT INTO policy_states(key,enabled,policy_revision,policy_version,updated_at)
         VALUES(?1,1,0,'policy.learning.foreground.v1',?2) ON CONFLICT(key) DO NOTHING",
        params![
            format!("policy.learning.foreground-wait.{id}"),
            completion.now_ms as i64
        ],
    )?;
    if first == 0 {
        return Ok(());
    }
    let ms = u64::try_from(wait.max(0)).map_err(|_| JobError::StorageFailure)?;
    let signature = completion.signature.key();
    apply(
        connection,
        Observation::Wait { ms },
        completion.tuning,
        &signature,
        completion.now_ms,
    )
}

/// A running job's sample with host pressure.
pub fn on_running_sample(connection: &Connection, sample: &RunningSample<'_>) -> JobResult<()> {
    let Some(pressure) = sample.host.memory_pressure else {
        return Ok(());
    };
    let signature = sample.signature.key();
    apply(
        connection,
        Observation::Pressure(pressure),
        sample.tuning,
        &signature,
        sample.now_ms,
    )
}

fn apply(
    connection: &Connection,
    observation: Observation,
    tuning: &PolicyTuning,
    signature: &str,
    now_ms: u64,
) -> JobResult<()> {
    let mut state = load(connection)?;
    let change = state.observe(observation, tuning, now_ms);
    save(connection, &state, tuning, now_ms)?;
    if let Some(change) = change {
        let evidence = evidence(&state, &change, tuning, signature);
        super::audit(connection, change.reason, &evidence, now_ms)?;
    }
    Ok(())
}

fn evidence(
    state: &ForegroundState,
    change: &Change,
    tuning: &PolicyTuning,
    signature: &str,
) -> LearnedEvidence {
    let mut evidence = LearnedEvidence::new(signature);
    evidence.sample_count = state.sample_count;
    evidence.confidence_permille = state.confidence_permille(tuning);
    evidence.headroom_before_permille = Some(change.before_permille);
    evidence.headroom_after_permille = Some(change.after_permille);
    evidence.foreground_wait_ms = state.wait_estimate_ms;
    evidence.pressure = change.pressure;
    evidence.fallback_reason = change.fallback_reason;
    evidence
}

fn pressure_tag(pressure: Option<MemoryPressure>) -> Option<&'static str> {
    pressure.map(|pressure| match pressure {
        MemoryPressure::Normal => "normal",
        MemoryPressure::Warning => "warning",
        MemoryPressure::Critical => "critical",
    })
}

fn parse_pressure(tag: Option<String>) -> JobResult<Option<MemoryPressure>> {
    tag.map(|tag| match tag.as_str() {
        "normal" => Ok(MemoryPressure::Normal),
        "warning" => Ok(MemoryPressure::Warning),
        "critical" => Ok(MemoryPressure::Critical),
        _ => Err(JobError::StorageFailure),
    })
    .transpose()
}

fn parse_fallback(tag: Option<String>) -> JobResult<Option<FallbackReason>> {
    tag.map(|tag| {
        serde_json::from_value(serde_json::Value::String(tag)).map_err(|_| JobError::StorageFailure)
    })
    .transpose()
}

fn unsigned(value: Option<i64>) -> JobResult<Option<u64>> {
    value
        .map(|value| u64::try_from(value).map_err(|_| JobError::StorageFailure))
        .transpose()
}

/// The stored state; L0 with no observation when no row exists.
pub fn load(connection: &Connection) -> JobResult<ForegroundState> {
    type Row = (
        i64,
        i64,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<i64>,
        Option<String>,
    );
    let row: Option<Row> = connection
        .query_row(
            "SELECT headroom_permille,sample_count,wait_estimate_ms,pressure,fallback_reason,last_step_at_ms,detail_json FROM policy_foreground_state WHERE scope=?1",
            [SCOPE],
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
        )
        .optional()?;
    let Some((headroom, samples, wait, pressure, fallback, last_step, detail)) = row else {
        return Ok(ForegroundState::default());
    };
    let detail: serde_json::Value = detail
        .map(|text| serde_json::from_str(&text).map_err(|_| JobError::StorageFailure))
        .transpose()?
        .unwrap_or_default();
    let count = |name: &str| detail[name].as_u64().unwrap_or(0);
    Ok(ForegroundState {
        headroom_permille: u32::try_from(headroom).map_err(|_| JobError::StorageFailure)?,
        sample_count: u64::try_from(samples).map_err(|_| JobError::StorageFailure)?,
        wait_estimate_ms: unsigned(wait)?,
        pressure: parse_pressure(pressure)?,
        fallback_reason: parse_fallback(fallback)?,
        last_step_at_ms: unsigned(last_step)?,
        since_step: count("since_step"),
        waited_since_step: count("waited_since_step"),
        immediate_since_step: count("immediate_since_step"),
        wait_at_step_ms: detail["wait_at_step_ms"].as_u64(),
    })
}

fn save(
    connection: &Connection,
    state: &ForegroundState,
    tuning: &PolicyTuning,
    now_ms: u64,
) -> JobResult<()> {
    let bound = tuning
        .foreground_bound_permille
        .max(state.headroom_permille);
    let detail = json!({
        "since_step": state.since_step,
        "waited_since_step": state.waited_since_step,
        "immediate_since_step": state.immediate_since_step,
        "wait_at_step_ms": state.wait_at_step_ms,
    });
    let fallback = state
        .fallback_reason
        .map(|reason| serde_json::to_value(reason).map_err(|_| JobError::StorageFailure))
        .transpose()?
        .and_then(|value| value.as_str().map(str::to_owned));
    let host = super::host_profile();
    connection.execute(
        "INSERT INTO policy_foreground_state(scope,headroom_permille,headroom_bound_permille,sample_count,wait_estimate_ms,confidence_permille,pressure,fallback_reason,policy_version,last_step_at_ms,host_logical_cores,host_memory_bytes,updated_at_ms,detail_json)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
         ON CONFLICT(scope) DO UPDATE SET headroom_permille=excluded.headroom_permille,headroom_bound_permille=excluded.headroom_bound_permille,sample_count=excluded.sample_count,wait_estimate_ms=excluded.wait_estimate_ms,confidence_permille=excluded.confidence_permille,pressure=excluded.pressure,fallback_reason=excluded.fallback_reason,policy_version=excluded.policy_version,last_step_at_ms=excluded.last_step_at_ms,host_logical_cores=excluded.host_logical_cores,host_memory_bytes=excluded.host_memory_bytes,updated_at_ms=excluded.updated_at_ms,detail_json=excluded.detail_json",
        params![
            SCOPE,
            state.headroom_permille,
            bound,
            state.sample_count as i64,
            state.wait_estimate_ms.map(|v| v as i64),
            state.confidence_permille(tuning),
            pressure_tag(state.pressure),
            fallback,
            LEARNING_POLICY_VERSION,
            state.last_step_at_ms.map(|v| v as i64),
            host.map(|h| i64::from(h.logical_cores)),
            host.map(|h| h.memory_bytes.min(i64::MAX as u64) as i64),
            now_ms as i64,
            detail.to_string(),
        ],
    )?;
    Ok(())
}
