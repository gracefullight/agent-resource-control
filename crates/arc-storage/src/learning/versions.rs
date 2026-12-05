//! Lane B (task-2b; POL-012 item 2): learned policy versions
//! (`policy_versions`) and `policy.rollback`.
//!
//! - [`record`]: each learned window step of a signature (grow or shrink,
//!   never a return to L0) is a new version of that signature's learned
//!   policy: the window state after the step, the host profile it was
//!   learned on and its parent (the previously active version). Called by
//!   `adaptive_windows::on_completion` in the step's transaction, so it runs
//!   only while `learning.enabled` and `traffic.adaptive` are ON; OFF records
//!   nothing.
//! - [`rollback`]: the compare-and-set of `policy.rollback`, in the daemon's
//!   IMMEDIATE transaction. The newest active version (0 when none) must be
//!   the expected one; its parent becomes active again, the signature's
//!   window is restored toward the parent's window (`adaptive::restore`: at
//!   most one step, inside `[1, l0_bound]`, rising only with confidence on
//!   the same profile, never out of an anomaly fallback, and not at all
//!   inside `adaptive_interval_ms` of the window's last change, where the
//!   audit records `window_after = window_before`) and exactly one
//!   `policy.changed` row with reason `policy_rolled_back` is written. It
//!   restores the previous learned version, never the static L0 policy, and
//!   signals no job. While `learning.enabled` is OFF it is refused before
//!   any write (`LEARNING_DISABLED`): no version, window or audit changes.
//!
//! Call sites (frozen): `learning::observe::completion` calls
//! [`on_completion`] (versions are recorded at the step itself, above);
//! the daemon's `learning_dispatch` calls [`rollback`].
use crate::adaptive_windows::{self, Stored};
use crate::jobs::{JobError, JobResult};
use crate::learning::observe::Completion;
use arc_ipc::learning::rollback::{RollbackRequest, RollbackResult};
use arc_policy::learning::{
    adaptive, host_profile::Treatment, HostProfile, LearnedEvidence, LearningReason,
    LEARNING_POLICY_VERSION,
};
use arc_traffic::{Policy, TrafficClass};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Versions are recorded at the learned step (`record`); a completion
/// without a step records none.
pub fn on_completion(_connection: &Connection, _completion: &Completion<'_>) -> JobResult<()> {
    Ok(())
}

/// One stored version.
#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub id: u64,
    pub policy_version: String,
    pub parent_id: Option<u64>,
    pub signature: Option<String>,
    pub state: Value,
    pub host: Option<HostProfile>,
}

fn id(value: i64) -> JobResult<u64> {
    u64::try_from(value).map_err(|_| JobError::StorageFailure)
}

fn load(connection: &Connection, id_: u64) -> JobResult<Option<Version>> {
    let row = connection
        .query_row(
            "SELECT id,policy_version,parent_id,signature_key,learned_state_json,
               host_logical_cores,host_memory_bytes FROM policy_versions WHERE id=?1",
            [id_ as i64],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                ))
            },
        )
        .optional()?;
    let Some((raw, policy_version, parent, signature, state, cores, memory)) = row else {
        return Ok(None);
    };
    Ok(Some(Version {
        id: id(raw)?,
        policy_version,
        parent_id: parent.map(id).transpose()?,
        signature,
        state: serde_json::from_str(&state).map_err(|_| JobError::StorageFailure)?,
        host: crate::adaptive_windows::stored_host(cores, memory),
    }))
}

/// The newest active version id across every scope; 0 when none.
pub fn current(connection: &Connection) -> JobResult<u64> {
    let newest: Option<i64> = connection.query_row(
        "SELECT max(id) FROM policy_versions WHERE active=1",
        [],
        |row| row.get(0),
    )?;
    newest.map_or(Ok(0), id)
}

/// The active version id of one signature's learned policy.
pub fn active(connection: &Connection, signature: &str) -> JobResult<Option<u64>> {
    connection
        .query_row(
            "SELECT id FROM policy_versions WHERE signature_key=?1 AND active=1",
            [signature],
            |row| row.get::<_, i64>(0),
        )
        .optional()?
        .map(id)
        .transpose()
}

/// The window of the signature's active learned version (its learned value).
pub fn active_window(connection: &Connection, signature: &str) -> JobResult<Option<u32>> {
    Ok(match active(connection, signature)? {
        Some(version) => load(connection, version)?.and_then(|v| {
            v.state["window_size"]
                .as_u64()
                .and_then(|w| u32::try_from(w).ok())
        }),
        None => None,
    })
}

/// The host profile the signature's active learned version was learned on.
pub fn active_host(connection: &Connection, signature: &str) -> JobResult<Option<HostProfile>> {
    Ok(match active(connection, signature)? {
        Some(version) => load(connection, version)?.and_then(|v| v.host),
        None => None,
    })
}

/// Record the window state of `changed` (just stepped) as the signature's
/// new active version. Returns `(previous active id, new id)`.
pub fn record(
    connection: &Connection,
    changed: &Stored,
    now_ms: u64,
) -> JobResult<(Option<u64>, u64)> {
    let parent = active(connection, &changed.signature)?;
    connection.execute(
        "UPDATE policy_versions SET active=0 WHERE signature_key=?1 AND active=1",
        [&changed.signature],
    )?;
    let state = json!({
        "window_size": changed.size,
        "l0_bound": changed.l0_bound,
        "window_version": changed.version,
        "previous_window": changed.previous_window,
        "last_reason": changed.last_reason,
        "class": changed.class,
    });
    let host = crate::learning::host_profile().or(changed.host);
    let (cores, memory) = crate::adaptive_windows::host_columns(host);
    connection.execute(
        "INSERT INTO policy_versions(policy_version,parent_id,signature_key,learned_state_json,
           host_logical_cores,host_memory_bytes,active,created_at_ms)
         VALUES(?1,?2,?3,?4,?5,?6,1,?7)",
        params![
            LEARNING_POLICY_VERSION,
            parent.map(|p| p as i64),
            changed.signature,
            state.to_string(),
            cores,
            memory,
            now_ms as i64,
        ],
    )?;
    Ok((parent, id(connection.last_insert_rowid())?))
}

fn class_of(tag: &str) -> Option<TrafficClass> {
    serde_json::from_value(Value::String(tag.to_owned())).ok()
}

/// `policy.rollback` (see the module docs). Runs in the caller's IMMEDIATE
/// transaction; a conflict or a missing parent changes nothing.
pub fn rollback(
    connection: &Connection,
    request: &RollbackRequest,
    now_ms: u64,
) -> JobResult<RollbackResult> {
    let current_version = current(connection)?;
    // SRS 11.6: `learning.enabled` OFF freezes every learned update, a
    // rollback included; refused before any write.
    if !crate::learning::gate(connection)?.learning_enabled {
        return Ok(RollbackResult::LearningDisabled { current_version });
    }
    if request.expected_version != current_version {
        return Ok(RollbackResult::Conflict { current_version });
    }
    let Some(from) = (current_version > 0)
        .then(|| load(connection, current_version))
        .transpose()?
        .flatten()
    else {
        return Ok(RollbackResult::NoPreviousVersion { current_version });
    };
    let Some(to) = from
        .parent_id
        .map(|parent| load(connection, parent))
        .transpose()?
        .flatten()
    else {
        return Ok(RollbackResult::NoPreviousVersion { current_version });
    };
    connection.execute(
        "UPDATE policy_versions SET active=0 WHERE id=?1",
        [from.id as i64],
    )?;
    connection.execute(
        "UPDATE policy_versions SET active=1,rolled_back_from=?2 WHERE id=?1",
        params![to.id as i64, from.id as i64],
    )?;
    let signature = from.signature.clone().unwrap_or_default();
    let mut evidence = LearnedEvidence::new(if signature.is_empty() {
        "host"
    } else {
        &signature
    });
    evidence.policy_version_before = Some(from.id);
    evidence.policy_version_after = Some(to.id);
    evidence.host_profile = crate::learning::host_profile();
    evidence.learned_host_profile = to.host;
    if let Some(stored) = adaptive_windows::load(connection, &signature)? {
        restore(connection, &stored, &to, &mut evidence, now_ms)?;
    }
    crate::learning::audit(
        connection,
        LearningReason::PolicyRolledBack,
        &evidence,
        now_ms,
    )?;
    Ok(RollbackResult::RolledBack {
        from_version: from.id,
        to_version: to.id,
        policy_version: to.policy_version,
        rolled_back_at_ms: now_ms,
    })
}

/// Restore the signature's window toward the version's window.
fn restore(
    connection: &Connection,
    stored: &Stored,
    to: &Version,
    evidence: &mut LearnedEvidence,
    now_ms: u64,
) -> JobResult<()> {
    let tuning = crate::learning::tuning();
    let count = adaptive_windows::sample_count(connection, &stored.signature)?;
    let confidence = adaptive::confidence(count, &tuning);
    let current = crate::learning::host_profile();
    let same_profile = match (current, to.host) {
        (Some(current), Some(learned)) => Treatment::of(current, learned) == Treatment::Same,
        _ => true,
    };
    let static_window = class_of(&stored.class)
        .map_or(1, |class| Policy::default().class(class).window)
        .min(stored.l0_bound);
    let target = to.state["window_size"]
        .as_u64()
        .and_then(|w| u32::try_from(w).ok())
        .unwrap_or(stored.size);
    let window = stored.window(static_window);
    let size = adaptive::restore(&window, target, confidence, same_profile, &tuning, now_ms);
    evidence.sample_count = count;
    evidence.confidence_permille = adaptive::permille(confidence);
    evidence.window_before = Some(stored.size);
    evidence.window_after = Some(size);
    evidence.fallback_reason = stored.fallback;
    if size != stored.size {
        adaptive_windows::set(connection, stored, size, stored.host, now_ms)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "versions_tests.rs"]
mod tests;
