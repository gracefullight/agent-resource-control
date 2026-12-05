//! What admission decided for one job, from its permit and its recorded
//! decisions: the reservation it was admitted with (before any TRF-016
//! raise), whether that reservation was learned, and whether learning was
//! OFF at admission.
use crate::jobs::{JobError, JobResult};
use arc_ipc::jobs::JobId;
use arc_policy::learning::{LearnedEvidence, LearningReason};
use rusqlite::{params, Connection, OptionalExtension};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Permit {
    pub memory_bytes: u64,
    pub cpu_millis: u64,
    pub generation: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Admitted {
    /// The permit's current reservation (raised values included).
    pub current: Option<Permit>,
    /// The memory reservation admission chose, before any raise.
    pub predicted_memory_bytes: Option<u64>,
    /// Predicted total CPU in core-seconds, captured at the grant.
    pub predicted_cpu_core_seconds: Option<f64>,
    /// A learned estimate replaced the static reservation.
    pub learned: bool,
    /// Admitted while `learning.enabled` was OFF (AT-POL-03).
    pub learning_disabled: bool,
}

fn reason_tag(reason: LearningReason) -> JobResult<String> {
    serde_json::to_value(reason)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .ok_or(JobError::StorageFailure)
}

fn admission_reason(
    connection: &Connection,
    job_id: &str,
    generation: Option<u64>,
) -> JobResult<Option<String>> {
    let Some(generation) = generation else {
        return Ok(None);
    };
    Ok(connection
        .query_row(
            "SELECT coalesce(json_extract(learned_evidence_json, '$.admission_learning_reason'),
                    reason_code) FROM policy_decisions
             WHERE job_id=?1 AND decision='admit' AND permit_generation=?2
             ORDER BY rowid DESC LIMIT 1",
            rusqlite::params![job_id, generation as i64],
            |row| row.get(0),
        )
        .optional()?)
}

/// Capture the CPU total for the effective grant inside its transaction,
/// immediately after writing the ordinary or fair-turn admission decision.
/// `policy::learned::parse_evidence` must strip this storage-only field.
pub fn record_cpu_prediction(
    connection: &Connection,
    job_id: &JobId,
    generation: u64,
    attribution: Option<(LearningReason, &LearnedEvidence)>,
) -> JobResult<()> {
    let Some((LearningReason::LearnedEstimate, evidence)) = attribution else {
        return Ok(());
    };
    let cpu = connection
        .query_row(
            "SELECT ewma_cpu_core_seconds FROM policy_learning_stats WHERE signature_key=?1",
            [&evidence.signature],
            |row| row.get::<_, Option<f64>>(0),
        )
        .optional()?
        .flatten()
        .filter(|cpu| cpu.is_finite() && *cpu >= 0.0);
    let Some(cpu) = cpu else {
        return Ok(());
    };
    connection.execute(
        "UPDATE policy_decisions SET learned_evidence_json=json_set(
           learned_evidence_json,'$.admission_cpu_core_seconds',?3)
         WHERE rowid=(SELECT rowid FROM policy_decisions
           WHERE job_id=?1 AND decision='admit' AND permit_generation=?2
           ORDER BY rowid LIMIT 1)
           AND learned_evidence_json IS NOT NULL
           AND json_type(learned_evidence_json,'$.admission_cpu_core_seconds') IS NULL",
        params![job_id.as_str(), generation as i64, cpu],
    )?;
    Ok(())
}

fn cpu_prediction(
    connection: &Connection,
    job_id: &str,
    generation: Option<u64>,
) -> JobResult<Option<f64>> {
    let Some(generation) = generation else {
        return Ok(None);
    };
    Ok(connection
        .query_row(
            "SELECT json_extract(learned_evidence_json,'$.admission_cpu_core_seconds')
             FROM policy_decisions WHERE job_id=?1 AND decision='admit' AND permit_generation=?2
               AND json_type(learned_evidence_json,'$.admission_cpu_core_seconds') IS NOT NULL
             ORDER BY rowid LIMIT 1",
            params![job_id, generation as i64],
            |row| row.get::<_, Option<f64>>(0),
        )
        .optional()?
        .flatten()
        .filter(|cpu| cpu.is_finite() && *cpu >= 0.0))
}

/// The ACTIVE permit of `job_id`, if any.
pub(crate) fn active_permit(connection: &Connection, job_id: &str) -> JobResult<Option<Permit>> {
    permit(connection, job_id, true)
}

/// `memory_bytes_est, cpu_millis_est, generation, state` of one permit row.
type PermitRow = (Option<i64>, Option<i64>, Option<i64>, String);

fn permit(connection: &Connection, job_id: &str, active: bool) -> JobResult<Option<Permit>> {
    let row: Option<PermitRow> = connection
        .query_row(
            "SELECT memory_bytes_est,cpu_millis_est,generation,state FROM permits WHERE job_id=?1",
            [job_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((Some(memory), Some(cpu), generation, state)) = row else {
        return Ok(None);
    };
    if active && state != "ACTIVE" {
        return Ok(None);
    }
    let unsigned = |v: i64| u64::try_from(v).map_err(|_| JobError::StorageFailure);
    Ok(Some(Permit {
        memory_bytes: unsigned(memory)?,
        cpu_millis: unsigned(cpu)?,
        generation: generation.map(unsigned).transpose()?,
    }))
}

/// The reservation before the first TRF-016 raise, from that raise's
/// recorded evidence.
fn before_first_raise(
    connection: &Connection,
    job_id: &str,
    generation: Option<u64>,
) -> JobResult<Option<u64>> {
    let Some(generation) = generation else {
        return Ok(None);
    };
    let evidence: Option<Option<String>> = connection
        .query_row(
            "SELECT learned_evidence_json FROM policy_decisions
             WHERE job_id=?1 AND reason_code=?2 AND permit_generation=?3 ORDER BY rowid LIMIT 1",
            params![
                job_id,
                reason_tag(LearningReason::ReservationRaised)?,
                generation as i64
            ],
            |r| r.get(0),
        )
        .optional()?;
    let evidence = crate::policy::learned::parse_evidence(evidence.flatten())?;
    Ok(evidence.and_then(|e| e.reservation_memory_before_bytes))
}

pub(crate) fn admitted(connection: &Connection, job_id: &str) -> JobResult<Admitted> {
    let current = permit(connection, job_id, false)?;
    let generation = current.and_then(|permit| permit.generation);
    let source = admission_reason(connection, job_id, generation)?;
    let learned = source.as_ref() == Some(&reason_tag(LearningReason::LearnedEstimate)?);
    let predicted = match before_first_raise(connection, job_id, generation)? {
        Some(before) => Some(before),
        None => current.map(|p| p.memory_bytes),
    };
    Ok(Admitted {
        current,
        predicted_memory_bytes: predicted,
        predicted_cpu_core_seconds: if learned {
            cpu_prediction(connection, job_id, generation)?
        } else {
            None
        },
        learned,
        learning_disabled: source.as_ref() == Some(&reason_tag(LearningReason::LearningDisabled)?),
    })
}
