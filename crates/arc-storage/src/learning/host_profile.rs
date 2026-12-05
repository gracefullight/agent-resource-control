//! Lane B (task-2b; POL-014 item 2): applying learned values on this host's
//! profile (`learning::host_profile()`). The rules are
//! `arc_policy::learning::host_profile::Treatment`.
//!
//! Call site (frozen): `learning::admission::learn` passes both proposals
//! through [`apply`] before they are composed. It runs only while
//! `learning.enabled` is ON (the OFF path returns before it), so OFF freezes
//! every rebase.
//!
//! - **Adaptive window** (with `traffic.adaptive` ON): a learned window row
//!   learned on another profile is rebased in the admission transaction
//!   toward its target: rescaled down on a host smaller in every dimension
//!   (`host_profile_rescaled`), otherwise toward the static window
//!   (`host_profile_low_confidence`). SRS 11.6 / R-013: each change is one
//!   step, at most one per `adaptive_interval_ms` from the row's last
//!   change, and writes its own `policy.changed` row (before/after differ
//!   by 1, both profiles); inside the interval the window stays. The row
//!   keeps the profile it was learned on until it reaches the target, then
//!   takes this host's. A row with no learned step (static window) or in its
//!   anomaly fallback keeps its window; only the profile is restamped.
//! - **Learned reservation**: a statistics row learned on another profile is
//!   applied as low confidence for this decision: never below the static
//!   reservation in any dimension, so no more jobs fit than with L0. The
//!   decision row records both profiles with reason
//!   `host_profile_low_confidence`; the row is restamped when a completion
//!   on this host folds a new sample ([`stamp_statistics`]).
//!
//! A profile that is unknown (not read, or recorded before schema 19) is
//! applied as learned on this host. Nothing here signals or stops a job.
use crate::adaptive_windows;
use crate::jobs::JobResult;
use crate::learning::admission::Context;
use arc_policy::learning::{
    adaptive, host_profile::Treatment, HostProfile, LearnedEvidence, Proposal,
};
use arc_traffic::{Policy, Resources};
use rusqlite::{params, Connection, OptionalExtension};

pub fn apply(
    connection: &Connection,
    context: &Context<'_>,
    estimate: Proposal<Resources>,
    window: Proposal<u32>,
) -> JobResult<(Proposal<Resources>, Proposal<u32>)> {
    let Some(current) = crate::learning::host_profile() else {
        return Ok((estimate, window));
    };
    let window = if context.gate.adaptive_active() {
        rebase_window(connection, context, current, window)?
    } else {
        window
    };
    let estimate = match estimate {
        Proposal::Learned {
            value,
            mut evidence,
        } => match statistics_profile(connection, &context.signature.key())? {
            Some(learned) if Treatment::of(current, learned) != Treatment::Same => {
                let fixed = context.policy.class(context.signature.class).reservation;
                let applied = Treatment::of(current, learned).reservation(value, fixed);
                evidence.host_profile = Some(current);
                evidence.learned_host_profile = Some(learned);
                evidence.reservation_memory_after_bytes = Some(applied.memory_bytes);
                evidence.reservation_cpu_after_millis = Some(applied.cpu_millis);
                Proposal::Learned {
                    value: applied,
                    evidence,
                }
            }
            _ => Proposal::Learned { value, evidence },
        },
        other => other,
    };
    Ok((estimate, window))
}

/// Rebase a window row learned on another profile (see the module docs).
fn rebase_window(
    connection: &Connection,
    context: &Context<'_>,
    current: HostProfile,
    window: Proposal<u32>,
) -> JobResult<Proposal<u32>> {
    let key = context.signature.key();
    let Some(stored) = adaptive_windows::load(connection, &key)? else {
        return Ok(window);
    };
    let Some(learned) = stored.host else {
        return Ok(window);
    };
    let treatment = Treatment::of(current, learned);
    let Some(reason) = treatment.reason() else {
        return Ok(window);
    };
    // A row that never learned a step holds the static (L0) window, and a
    // row in its anomaly fallback keeps it: nothing learned to move, so only
    // the profile is restamped, silently and without restarting the rate
    // limit.
    if stored.last_reason.is_none() || stored.fallback.is_some() {
        restamp(connection, &key, current)?;
        return Ok(window);
    }
    let class = context.signature.class;
    let static_window = Policy::default().class(class).window.min(stored.l0_bound);
    // The learned value is the active version's window (a rebase step moves
    // the row, not the version), so the target does not shrink with each step.
    let anchor = crate::learning::versions::active_window(connection, &key)?.unwrap_or(stored.size);
    let target = treatment
        .target(anchor, static_window, stored.l0_bound)
        .min(stored.size);
    let size = treatment.step(
        &stored.window(static_window),
        anchor,
        context.tuning,
        context.now_ms,
    );
    if size != stored.size {
        // One step: the row keeps the profile it was learned on until it
        // reaches its target, so the next interval can take the next step.
        let host = if size <= target { current } else { learned };
        adaptive_windows::set(connection, &stored, size, Some(host), context.now_ms)?;
        let count = adaptive_windows::sample_count(connection, &key)?;
        let mut evidence = LearnedEvidence::new(&key);
        evidence.sample_count = count;
        evidence.confidence_permille =
            adaptive::permille(adaptive::confidence(count, context.tuning));
        evidence.window_before = Some(stored.size);
        evidence.window_after = Some(size);
        evidence.pressure = context.effective.observation.pressure;
        evidence.host_profile = Some(current);
        evidence.learned_host_profile = Some(learned);
        evidence.policy_version_after = crate::learning::versions::active(connection, &key)?;
        crate::learning::audit(connection, reason, &evidence, context.now_ms)?;
    } else if size <= target {
        // Already at its target: nothing moves; the profile is restamped.
        restamp(connection, &key, current)?;
    }
    // Inside the interval the window stays where it is. This decision never
    // applies more than the (stepped) stored window.
    Ok(match window {
        Proposal::Learned {
            mut evidence,
            value,
        } => {
            let applied = value.min(size).max(1);
            evidence.window_after = Some(applied);
            evidence.host_profile = Some(current);
            evidence.learned_host_profile = Some(learned);
            Proposal::Learned {
                value: applied,
                evidence,
            }
        }
        other => other,
    })
}

/// Stamp this host's profile on a window row without changing its window,
/// version or rate limit.
fn restamp(connection: &Connection, signature: &str, current: HostProfile) -> JobResult<()> {
    let (cores, memory) = adaptive_windows::host_columns(Some(current));
    connection.execute(
        "UPDATE policy_adaptive_windows SET host_logical_cores=?2,host_memory_bytes=?3
         WHERE signature_key=?1",
        params![signature, cores, memory],
    )?;
    Ok(())
}

/// The profile a signature's learned statistics were learned on.
fn statistics_profile(connection: &Connection, signature: &str) -> JobResult<Option<HostProfile>> {
    Ok(connection
        .query_row(
            "SELECT host_logical_cores,host_memory_bytes FROM policy_learning_stats
             WHERE signature_key=?1",
            [signature],
            |row| Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, Option<i64>>(1)?)),
        )
        .optional()?
        .and_then(|(cores, memory)| adaptive_windows::stored_host(cores, memory)))
}

/// Stamp this host's profile on a signature's statistics row after a
/// completion on this host folded a sample into it (learning ON only).
pub fn stamp_statistics(connection: &Connection, signature: &str) -> JobResult<()> {
    let (cores, memory) = adaptive_windows::host_columns(crate::learning::host_profile());
    if cores.is_none() {
        return Ok(());
    }
    connection.execute(
        "UPDATE policy_learning_stats SET host_logical_cores=?2,host_memory_bytes=?3
         WHERE signature_key=?1",
        params![signature, cores, memory],
    )?;
    Ok(())
}
