//! Lane B (task-2b): Adaptive Execution Window storage (POL-005, POL-007,
//! TRF-011, R-013, AT-POL-01): `policy_adaptive_windows` and
//! `policy_job_observations`. The rules are `arc_policy::learning::adaptive`.
//!
//! - [`on_running_sample`]: each process-tree sample of a RUNNING job folds
//!   the host swap, memory pressure and the number of RUNNING jobs of its
//!   signature into the job's observation row.
//! - [`on_completion`]: consumes each terminal observation once and recomputes
//!   the signature's window from runs started since its last change.
//!   A step or a return to L0 writes the window row and one `policy.changed`
//!   audit row with before/after, sample count, confidence, the learned
//!   estimate when Lane A has one, the reason and the policy version.
//!   Each change saves the preceding window's rates for the next regression
//!   comparison, including a shrink that leaves the window above L0.
//! - [`window`]: the admission proposal. A learned window applies only when
//!   it differs from the static one for this decision (the class already
//!   holds `min(window, static)` permits); after a return to L0 every
//!   admission records its `fallback_reason`.
//!
//! All hooks run only while `learning.enabled` and `traffic.adaptive` are ON
//! (the shared gate), so OFF keeps the static windows and freezes every row.
//! Nothing here signals or stops a running job: a smaller window only makes
//! new admissions wait.
mod store;

use crate::{
    jobs::{JobError, JobResult},
    learning::{
        admission::Context,
        observe::{Completion, RunningSample},
    },
};
use arc_ipc::learning::{AdaptiveWindow, AdaptiveWindows, MAX_ROWS, SCHEMA_VERSION};
use arc_policy::learning::{
    adaptive::{self, severity, Step},
    l0_window_bound, LearnedEvidence, LearningGate, LearningReason, PolicyTuning, Proposal,
    WorkloadSignature,
};
use arc_traffic::{Policy, TrafficClass};
use rusqlite::Connection;

pub use store::Stored;
pub(crate) use store::{host as stored_host, host_columns};

/// The static (L0) class window. Class windows are compiled constants: the
/// daemon's explicit Traffic configuration changes only the budget and the
/// start rate (`db_worker::traffic_configuration`).
fn static_window(class: TrafficClass) -> u32 {
    Policy::default().class(class).window
}

fn class_of(tag: &str) -> Option<TrafficClass> {
    serde_json::from_value(serde_json::Value::String(tag.to_owned())).ok()
}

fn evidence(stored: &Stored, sample_count: u64, tuning: &PolicyTuning) -> LearnedEvidence {
    let mut evidence = LearnedEvidence::new(&stored.signature);
    evidence.sample_count = sample_count;
    evidence.confidence_permille = adaptive::permille(adaptive::confidence(sample_count, tuning));
    evidence.window_before = stored.previous_window;
    evidence.window_after = Some(stored.size);
    evidence.fallback_reason = stored.fallback;
    evidence
}

/// The signature's class window at admission. `Learned` replaces the static
/// window (clamped to `[1, l0_window_bound]` by the caller); `Fallback`
/// returns to the static window with a `fallback_reason`. Called only while
/// both switches are ON.
pub fn window(connection: &Connection, context: &Context<'_>) -> JobResult<Proposal<u32>> {
    let class = context.signature.class;
    let static_size = context.policy.class(class).window;
    let l0 = l0_window_bound(context.policy, class);
    let stored = store::ensure(
        connection,
        context.signature,
        static_size,
        l0,
        context.now_ms,
    )?;
    let count = store::sample_count(connection, &stored.signature)?;
    let mut evidence = evidence(&stored, count, context.tuning);
    if stored.fallback.is_some() {
        evidence.window_after = Some(static_size);
        return Ok(Proposal::Fallback { evidence });
    }
    let shrunk = stored.last_reason == Some(LearningReason::WindowShrunk);
    if stored.size == static_size && !shrunk {
        return Ok(Proposal::Static);
    }
    let active = store::active(connection, &stored.class)?;
    if active < stored.size.min(static_size) {
        // Both windows admit here: the decision is the static one.
        return Ok(Proposal::Static);
    }
    Ok(Proposal::Learned {
        value: stored.size,
        evidence,
    })
}

/// A completed job's outcome for its signature's window and regression
/// guard. Called in the Meter learning savepoint while both switches are ON.
pub fn on_completion(connection: &Connection, completion: &Completion<'_>) -> JobResult<()> {
    let job_id = completion.job.job_id.as_str();
    let key = completion.signature.key();
    let Some(started_at_ms) = store::consume_completion(connection, job_id, &key)? else {
        return Ok(());
    };
    let Some(mut stored) = store::load(connection, &key)? else {
        return Ok(());
    };
    if stored
        .last_change_at_ms
        .is_some_and(|change| started_at_ms <= change as i64)
    {
        return store::prune(connection, &key);
    }
    let tuning = completion.tuning;
    let class = completion.signature.class;
    let static_size = static_window(class).min(stored.l0_bound);
    let limit = tuning
        .hysteresis_count
        .max(tuning.regression_window_jobs)
        .max(1);
    let runs = store::recent_runs(connection, &key, stored.last_change_at_ms, limit)?;
    if runs.is_empty() {
        return store::prune(connection, &key);
    }
    let baseline = store::solo_baseline(connection, &key)?;
    let count = store::sample_count(connection, &key)?;
    let now = completion.now_ms;
    let window = stored.window(static_size);
    let assessment = adaptive::assess(&window, &runs, baseline, count, tuning, now);
    stored.recent_failure_rate = assessment.recent_failure_rate;
    stored.recent_swap_growth_bytes = assessment.recent_swap_growth_bytes;
    store::note(
        connection,
        &key,
        assessment.recent_failure_rate,
        assessment.recent_swap_growth_bytes,
        assessment.pending,
        now,
    )?;
    let (size, reason, fallback) = match assessment.step {
        Step::Keep => {
            store::prune(connection, &key)?;
            return Ok(());
        }
        Step::Grow(size) => (size, LearningReason::WindowGrown, None),
        Step::Shrink(size) => (size, LearningReason::WindowShrunk, stored.fallback),
        Step::Fallback(reason) => (static_size, LearningReason::FallbackL0, Some(reason)),
    };
    let guarded = &runs[..runs.len().min(tuning.regression_window_jobs as usize)];
    let mut audit = evidence(&stored, count, tuning);
    audit.window_before = Some(stored.size);
    audit.window_after = Some(size);
    audit.fallback_reason = fallback;
    audit.pressure = guarded
        .iter()
        .map(|run| run.max_pressure)
        .max_by_key(|pressure| severity(*pressure))
        .flatten();
    (audit.estimate_memory_bytes, audit.p95_memory_bytes) = store::estimates(connection, &key)?;
    store::change(connection, &stored, size, reason, fallback, now)?;
    // POL-012 item 2: each learned step is a new learned policy version; a
    // return to L0 is not a learned version.
    if learned_step(reason) {
        let changed = store::load(connection, &key)?.ok_or(JobError::StorageFailure)?;
        let (before, after) = crate::learning::versions::record(connection, &changed, now)?;
        audit.policy_version_before = before;
        audit.policy_version_after = Some(after);
    }
    audit.host_profile = crate::learning::host_profile();
    crate::learning::audit(connection, reason, &audit, now)?;
    store::prune(connection, &key)
}

fn learned_step(reason: LearningReason) -> bool {
    matches!(
        reason,
        LearningReason::WindowGrown | LearningReason::WindowShrunk
    )
}

/// Completed observed runs of the signature (the adaptive sample count).
pub(crate) fn sample_count(connection: &Connection, signature: &str) -> JobResult<u64> {
    store::sample_count(connection, signature)
}

/// Load one stored window by signature key.
pub(crate) fn load(connection: &Connection, signature: &str) -> JobResult<Option<Stored>> {
    store::load(connection, signature)
}

/// Set a window outside a learned step (rollback, host-profile rebase).
pub(crate) fn set(
    connection: &Connection,
    before: &Stored,
    size: u32,
    host: Option<arc_policy::learning::HostProfile>,
    now_ms: u64,
) -> JobResult<()> {
    store::set(connection, before, size, host, now_ms)
}

/// Overlap, swap and pressure of a running job. Called only while both
/// switches are ON.
pub fn on_running_sample(connection: &Connection, sample: &RunningSample<'_>) -> JobResult<()> {
    let overlap = store::overlap(connection, sample.signature)?;
    store::observe(
        connection,
        sample.job.job_id.as_str(),
        &sample.signature.key(),
        sample.host.swap_used_bytes,
        sample.host.memory_pressure,
        overlap,
        sample.now_ms,
    )
}

/// `policy.adaptive_windows` (`arcctl policy windows --json`); `policy` is
/// the frozen static Traffic policy.
pub fn read(
    connection: &Connection,
    gate: LearningGate,
    policy: &Policy,
    _now_ms: u64,
) -> JobResult<AdaptiveWindows> {
    let mut windows = Vec::new();
    for stored in store::list(connection, MAX_ROWS)? {
        let Some(class) = class_of(&stored.class) else {
            continue;
        };
        let l0_bound = l0_window_bound(policy, class);
        windows.push(AdaptiveWindow {
            window: stored.size.clamp(1, l0_bound),
            l0_bound,
            static_window: policy.class(class).window.min(l0_bound),
            version: stored.version,
            last_change_at_ms: stored.last_change_at_ms,
            last_reason: stored.last_reason,
            fallback_reason: stored.fallback,
            recent_failure_rate: stored.recent_failure_rate,
            recent_swap_growth_bytes: stored.recent_swap_growth_bytes,
            policy_version: stored.policy_version,
            updated_at_ms: stored.updated_at_ms,
            signature: stored.signature,
            class: stored.class,
        });
    }
    Ok(AdaptiveWindows {
        schema_version: SCHEMA_VERSION,
        learning_enabled: gate.learning_enabled,
        adaptive_enabled: gate.adaptive_enabled,
        windows,
    })
}

/// The stored window of one signature (tests and diagnostics).
pub fn stored(connection: &Connection, signature: &WorkloadSignature) -> JobResult<Option<Stored>> {
    store::load(connection, &signature.key())
}

#[cfg(test)]
#[path = "adaptive_windows/tests.rs"]
mod tests;
