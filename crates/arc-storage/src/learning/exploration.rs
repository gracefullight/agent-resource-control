//! Lane B (task-2b; POL-011, POL-012 item 1): the exploration ledger
//! (`policy_explorations`). The rules are `arc_policy::learning::explore`.
//!
//! Call site (frozen): `learning::admission::learn` passes the adaptive
//! window proposal through [`explore`] while `traffic.adaptive` (and so
//! `learning.enabled`) is active; with either OFF nothing here runs.
//!
//! One decision per job: the first evaluation of a job's admission decides
//! and records it (`explored`, `refused` with its reason, or
//! `budget_exhausted`), with the generator state after it, the budget
//! before and after, the policy version, pressure, sample count and
//! confidence, and writes one `policy.changed` row (reason `exploration`,
//! or `budget_exhausted` for a spent budget). Inside `adaptive_interval_ms`
//! of the stored window's last change (a learned step, rollback or rebase)
//! or of the signature's latest `explored` row nothing is eligible, so
//! nothing is recorded and the window does not move (R-013, SRS 11.6: at
//! most one step per interval). Later polls of that job reuse
//! the recorded choice, and apply it only while pressure is Normal and the
//! guard still passes; a choice that is not eligible records nothing. A
//! window learned on another host profile (its active version's profile)
//! is low confidence here, so it is never explored. The
//! generator state is per signature, starting at `exploration_seed`, so a
//! signature's sequence of choices replays from its rows. Nothing here
//! changes the stored window, signals or stops a job. A power hold (NFR-028,
//! `learning::power`) pauses an otherwise eligible exploration: it is
//! recorded as `refused` with the hold as `refused_reason`.
use crate::adaptive_windows;
use crate::jobs::JobResult;
use crate::learning::admission::Context;
use arc_core::meter::MemoryPressure;
use arc_policy::learning::{
    adaptive,
    explore::{self, Choice, Refusal, Region},
    host_profile::Treatment,
    l0_window_bound, LearnedEvidence, LearningReason, Proposal, LEARNING_POLICY_VERSION,
};
use rusqlite::{params, Connection, OptionalExtension};

fn pressure_tag(pressure: Option<MemoryPressure>) -> Option<&'static str> {
    pressure.map(|p| match p {
        MemoryPressure::Normal => "normal",
        MemoryPressure::Warning => "warning",
        MemoryPressure::Critical => "critical",
    })
}

/// The recorded decision of one job: `(outcome, chosen window, evidence)`.
type Recorded = (String, Option<u32>, Option<String>);

fn recorded(connection: &Connection, job_id: &str) -> JobResult<Option<Recorded>> {
    Ok(connection
        .query_row(
            "SELECT outcome,chosen_window,detail_json FROM policy_explorations WHERE job_id=?1",
            [job_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<i64>>(1)?
                        .and_then(|w| u32::try_from(w).ok()),
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?)
}

/// The signature's generator state, spent explorations and the time of its
/// latest exploration.
fn ledger(
    connection: &Connection,
    signature: &str,
    seed: u64,
) -> JobResult<(u64, u32, Option<u64>)> {
    let state: Option<String> = connection
        .query_row(
            "SELECT seed_state FROM policy_explorations WHERE signature_key=?1
             ORDER BY id DESC LIMIT 1",
            [signature],
            |row| row.get(0),
        )
        .optional()?;
    let (spent, latest): (i64, Option<i64>) = connection.query_row(
        "SELECT count(*),max(decided_at_ms) FROM policy_explorations
         WHERE signature_key=?1 AND outcome='explored'",
        [signature],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok((
        state
            .as_deref()
            .and_then(explore::decode_state)
            .unwrap_or(seed),
        u32::try_from(spent).unwrap_or(u32::MAX),
        latest.map(|at| u64::try_from(at).unwrap_or(0)),
    ))
}

/// The window proposal after this job's exploration decision.
pub fn explore(
    connection: &Connection,
    context: &Context<'_>,
    window: Proposal<u32>,
) -> JobResult<Proposal<u32>> {
    if matches!(window, Proposal::Fallback { .. }) || !context.gate.adaptive_active() {
        return Ok(window);
    }
    let key = context.signature.key();
    let Some(stored) = adaptive_windows::load(connection, &key)? else {
        return Ok(window);
    };
    let class = context.signature.class;
    let l0 = l0_window_bound(context.policy, class).min(stored.l0_bound.max(1));
    let base = stored.size.clamp(1, l0);
    let pressure = context.effective.observation.pressure;
    let normal = pressure == Some(MemoryPressure::Normal);
    if let Some((outcome, chosen, detail)) = recorded(connection, context.job_id.as_str())? {
        return Ok(match (outcome.as_str(), chosen) {
            ("explored", Some(chosen)) if normal && stored.fallback.is_none() => {
                let evidence = detail
                    .and_then(|text| serde_json::from_str::<LearnedEvidence>(&text).ok())
                    .unwrap_or_else(|| LearnedEvidence::new(&key));
                Proposal::Learned {
                    value: chosen.clamp(1, l0),
                    evidence,
                }
            }
            _ => window,
        });
    }
    let tuning = context.tuning;
    let count = adaptive_windows::sample_count(connection, &key)?;
    let current = crate::learning::host_profile();
    // The profile the learned window was learned on: its active version's
    // (a host-profile rebase restamps the row, not the version), else the
    // row's.
    let learned_host = crate::learning::versions::active_host(connection, &key)?.or(stored.host);
    let same_profile = match (current, learned_host) {
        (Some(current), Some(learned)) => Treatment::of(current, learned) == Treatment::Same,
        _ => true,
    };
    // A value learned on another host profile is low confidence here.
    let confidence = if same_profile {
        adaptive::confidence(count, tuning)
    } else {
        0.0
    };
    let (state, spent, last_explored_at_ms) = ledger(connection, &key, tuning.exploration_seed)?;
    let budget_left = tuning.exploration_budget.saturating_sub(spent);
    let region = Region {
        base,
        l0_bound: l0,
        pressure,
        confidence,
        guard_passing: stored.fallback.is_none(),
        learning_active: context.gate.learning_active(),
        budget_left,
        now_ms: context.now_ms,
        last_change_at_ms: stored.last_change_at_ms,
        last_explored_at_ms,
        power: super::power::current().primary(),
    };
    let choice = explore::decide(&region, tuning, state);
    let mut evidence = LearnedEvidence::new(&key);
    evidence.sample_count = count;
    evidence.confidence_permille = adaptive::permille(confidence);
    evidence.window_before = Some(base);
    evidence.window_after = Some(base);
    evidence.pressure = pressure;
    evidence.exploration_budget_before = Some(budget_left);
    evidence.exploration_budget_after = Some(budget_left);
    evidence.policy_version_after = crate::learning::versions::active(connection, &key)?;
    evidence.host_profile = current;
    evidence.learned_host_profile = learned_host;
    let (outcome, refused, chosen, state_after, reason) = match choice {
        Choice::NotEligible => return Ok(window),
        Choice::Refused(refusal) => (
            if refusal == Refusal::BudgetExhausted {
                "budget_exhausted"
            } else {
                "refused"
            },
            Some(refusal.as_str()),
            None,
            state,
            if refusal == Refusal::BudgetExhausted {
                LearningReason::BudgetExhausted
            } else {
                LearningReason::Exploration
            },
        ),
        Choice::Explore { window, state } => {
            evidence.window_after = Some(window);
            evidence.exploration_budget_after = Some(budget_left - 1);
            (
                "explored",
                None,
                Some(window),
                state,
                LearningReason::Exploration,
            )
        }
    };
    let detail =
        serde_json::to_string(&evidence).map_err(|_| crate::jobs::JobError::StorageFailure)?;
    connection.execute(
        "INSERT INTO policy_explorations(signature_key,job_id,base_window,chosen_window,l0_bound,
           seed_state,budget_before,budget_after,outcome,refused_reason,policy_version,pressure,
           sample_count,confidence_permille,decided_at_ms,detail_json)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
        params![
            key,
            context.job_id.as_str(),
            base,
            chosen,
            l0,
            explore::encode_state(state_after),
            budget_left,
            evidence.exploration_budget_after,
            outcome,
            refused,
            LEARNING_POLICY_VERSION,
            pressure_tag(pressure),
            count as i64,
            evidence.confidence_permille,
            context.now_ms as i64,
            detail,
        ],
    )?;
    crate::learning::audit(connection, reason, &evidence, context.now_ms)?;
    Ok(match chosen {
        Some(value) => Proposal::Learned { value, evidence },
        None => window,
    })
}
