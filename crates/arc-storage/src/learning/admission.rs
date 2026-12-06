//! The admission hook (Phase 4 contract, wave 1; SRS 11.4-11.7).
//!
//! `jobs::traffic::admission::try_grant` calls [`apply`] once per short-job
//! grant attempt, after the Critical memory hold and before the window and
//! budget decision, inside the same admission transaction. The returned
//! policy replaces the frozen static (L0) policy for that decision only, and
//! [`Attempt::record_wait`] / [`Attempt::record_admit`] record the decision.
//!
//! Composition (frozen; lanes implement only the providers):
//! - no signature (long lease, remote, unknown): the static policy;
//! - `learning.enabled` OFF: the static policy, and a grant is recorded as
//!   `learning_disabled` (AT-POL-03);
//! - otherwise Lane A's `learning_stats::estimate` may replace the class
//!   reservation and, with `traffic.adaptive` also ON, Lane B's
//!   `adaptive_windows::window` may replace the class window. The window is
//!   clamped to `[1, l0_window_bound]`; a proposal that fails
//!   `Policy::validate` falls back to the static policy with
//!   `invalid_learned_policy`. Critical underprediction uses both the static
//!   reservation and static window. A failure-rate or swap regression of the
//!   window (POL-007) also uses both static values, and its `fallback_l0`
//!   evidence keeps the rejected learned estimate.
//!
//! Phase 5 (NFR-028): while learning is active, a power hold
//! (`learning::power`) caps a grown learned window at the static one and
//! each decision recorded through [`Attempt`] carries its `power_reason`.
//!
//! The Critical hold runs before this hook, so no learned value admits a
//! memory-intensive job under Critical pressure (SRS 11.6). Nothing here
//! signals or stops a running job.
use crate::jobs::{JobError, JobResult};
use arc_ipc::jobs::{JobId, JobSnapshot};
use arc_policy::{
    learning::{
        host_profile::Treatment, l0_window_bound, FallbackReason, LearnedEvidence, LearningGate,
        LearningReason, PolicyTuning, Proposal, WorkloadSignature,
    },
    DecisionKind as K, DecisionReason as D, EffectivePolicy, NegotiatedReason as N,
};
use arc_traffic::{Policy, Resources, TrafficClass};
use rusqlite::Connection;

/// What a provider sees for one grant attempt.
pub struct Context<'a> {
    pub job_id: &'a JobId,
    pub signature: &'a WorkloadSignature,
    /// The frozen static Traffic policy (L0).
    pub policy: &'a Policy,
    pub effective: &'a EffectivePolicy,
    pub gate: LearningGate,
    pub tuning: &'a PolicyTuning,
    pub now_ms: u64,
}

/// The policy of one grant attempt and how its decision is recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct Learned {
    pub policy: Policy,
    admit: Option<(LearningReason, LearnedEvidence)>,
    shrunk: Option<LearnedEvidence>,
    fallback: Option<LearnedEvidence>,
    /// NFR-028: the power hold of this decision while learning is active.
    power: Option<arc_policy::learning::power::PowerHold>,
}

impl Learned {
    /// The static policy, recorded exactly as before Phase 4.
    pub fn unchanged(policy: &Policy) -> Self {
        Self {
            policy: *policy,
            admit: None,
            shrunk: None,
            fallback: None,
            power: None,
        }
    }

    /// Record a wait decided under [`Self::policy`]. A class-window wait
    /// under a shrunk adaptive window is `window_shrunk`.
    pub fn record_wait(
        &self,
        connection: &Connection,
        job_id: &JobId,
        effective: &EffectivePolicy,
        reason: D,
        now: u64,
    ) -> JobResult<()> {
        let learned = crate::policy::learned::record;
        match (&self.shrunk, &self.fallback) {
            (Some(evidence), _) if reason == D::ClassWindow => learned(
                connection,
                job_id,
                effective,
                K::Wait,
                N::Learning(LearningReason::WindowShrunk),
                Some(evidence),
                None,
                now,
            ),
            (_, Some(evidence)) => learned(
                connection,
                job_id,
                effective,
                K::Wait,
                N::Recorded(reason),
                Some(evidence),
                None,
                now,
            ),
            // A budget wait under a learned reservation keeps that estimate's
            // evidence: the reservation it was measured against (MTR-013).
            _ => match &self.admit {
                Some((LearningReason::LearnedEstimate, evidence))
                    if matches!(reason, D::CpuBudget | D::MemoryBudget) =>
                {
                    learned(
                        connection,
                        job_id,
                        effective,
                        K::Wait,
                        N::Recorded(reason),
                        Some(evidence),
                        None,
                        now,
                    )
                }
                _ => {
                    crate::policy::record(connection, job_id, effective, K::Wait, reason, None, now)
                }
            },
        }
    }

    /// Record a grant decided under [`Self::policy`].
    pub fn record_admit(
        &self,
        connection: &Connection,
        job_id: &JobId,
        effective: &EffectivePolicy,
        generation: u64,
        now: u64,
    ) -> JobResult<()> {
        match &self.admit {
            Some((reason, evidence)) => crate::policy::learned::record(
                connection,
                job_id,
                effective,
                K::Admit,
                N::Learning(*reason),
                Some(evidence),
                Some(generation),
                now,
            ),
            None => crate::policy::record(
                connection,
                job_id,
                effective,
                K::Admit,
                D::Admitted,
                Some(generation),
                now,
            ),
        }
    }
}

fn with_pressure(mut evidence: LearnedEvidence, effective: &EffectivePolicy) -> LearnedEvidence {
    evidence.pressure = effective.observation.pressure;
    evidence
}

fn fallback(signature: &WorkloadSignature, reason: FallbackReason) -> LearnedEvidence {
    let mut evidence = LearnedEvidence::new(&signature.key());
    evidence.fallback_reason = Some(reason);
    evidence
}

/// One grant attempt: its [`Learned`] policy and the decision's context.
pub struct Attempt {
    pub learned: Learned,
    job_id: JobId,
    effective: EffectivePolicy,
    now_ms: u64,
}

impl Attempt {
    /// The policy this attempt's window and budget decision uses.
    pub fn policy(&self) -> &Policy {
        &self.learned.policy
    }
    pub fn record_wait(&self, connection: &Connection, reason: D) -> JobResult<()> {
        let (id, effective) = (&self.job_id, &self.effective);
        self.learned
            .record_wait(connection, id, effective, reason, self.now_ms)?;
        self.stamp(connection)
    }
    pub fn record_admit(&self, connection: &Connection, generation: u64) -> JobResult<()> {
        let (id, effective) = (&self.job_id, &self.effective);
        self.learned
            .record_admit(connection, id, effective, generation, self.now_ms)?;
        self.stamp(connection)
    }
    /// NFR-028: the decision just recorded carries the power hold.
    fn stamp(&self, connection: &Connection) -> JobResult<()> {
        match self.learned.power {
            Some(hold) => super::power::stamp_decision(connection, self.job_id.as_str(), hold),
            None => Ok(()),
        }
    }
    /// The effective policy another queued job would be decided under now,
    /// for queue-head and backfill evaluation: each candidate is assessed
    /// with its own learned estimate and window, never the polling job's.
    pub fn policy_of(
        &self,
        connection: &Connection,
        job_id: &str,
        static_policy: &Policy,
    ) -> JobResult<Policy> {
        if job_id == self.job_id.as_str() {
            return Ok(self.learned.policy);
        }
        let id = JobId::try_from(job_id.to_owned()).map_err(|_| JobError::StorageFailure)?;
        let Some(job) = crate::jobs::get(connection, &id)? else {
            return Ok(*static_policy);
        };
        let (effective, now) = (&self.effective, self.now_ms);
        Ok(learn(connection, &job, static_policy, effective, now)?.policy)
    }
    /// The learning attribution [`Self::record_admit`] would record. A
    /// fair-turn grant displays its fairness reason and keeps this attribution.
    pub fn admit_evidence(&self) -> Option<(LearningReason, &LearnedEvidence)> {
        self.learned
            .admit
            .as_ref()
            .map(|(reason, evidence)| (*reason, evidence))
    }
}

/// The learned policy of one grant attempt (see the module docs).
pub fn apply(
    connection: &Connection,
    job: &JobSnapshot,
    policy: &Policy,
    effective: &EffectivePolicy,
    now_ms: u64,
) -> JobResult<Attempt> {
    let learned = learn(connection, job, policy, effective, now_ms)?;
    Ok(Attempt {
        learned,
        job_id: job.job_id.clone(),
        effective: effective.clone(),
        now_ms,
    })
}

fn learn(
    connection: &Connection,
    job: &JobSnapshot,
    policy: &Policy,
    effective: &EffectivePolicy,
    now_ms: u64,
) -> JobResult<Learned> {
    let Some(signature) = super::signature(connection, job)? else {
        return Ok(Learned::unchanged(policy));
    };
    let gate = super::gate(connection)?;
    if !gate.learning_active() {
        let mut learned = Learned::unchanged(policy);
        let evidence = with_pressure(LearnedEvidence::new(&signature.key()), effective);
        learned.admit = Some((LearningReason::LearningDisabled, evidence));
        return Ok(learned);
    }
    let tuning = super::tuning();
    let context = Context {
        job_id: &job.job_id,
        signature: &signature,
        policy,
        effective,
        gate,
        tuning: &tuning,
        now_ms,
    };
    let estimate = crate::learning_stats::estimate(connection, &context)?;
    let window = if gate.adaptive_active() {
        let window = crate::adaptive_windows::window(connection, &context)?;
        super::exploration::explore(connection, &context, window)? // Lane B hook
    } else {
        Proposal::Static
    };
    let (estimate, window) = super::host_profile::apply(connection, &context, estimate, window)?;
    // NFR-028: under a power hold no grown window is used.
    let holds = super::power::current();
    let window = super::power::cap(window, holds, policy.class(signature.class).window);
    if gate.adaptive_active() {
        super::power::stamp_window(connection, &signature.key(), holds.primary())?;
    }
    let mut learned = compose(policy, &signature, effective, estimate, window);
    learned.power = holds.primary();
    Ok(learned)
}

/// The frozen composition of the two proposals.
pub fn compose(
    policy: &Policy,
    signature: &WorkloadSignature,
    effective: &EffectivePolicy,
    estimate: Proposal<Resources>,
    mut window: Proposal<u32>,
) -> Learned {
    let class = signature.class;
    let static_window = policy.class(class).window;
    let mut learned = Learned::unchanged(policy);
    let mut candidate = *policy;
    let slot = class_slot(&mut candidate, class);
    let mut admit = None;
    match estimate {
        Proposal::Static => {}
        Proposal::Learned { value, evidence } => {
            slot.reservation = value;
            // POL-014: a reservation learned on another host profile is
            // applied as low confidence (never below the static one).
            let reason = if evidence.learned_host_profile.is_some() {
                LearningReason::HostProfileLowConfidence
            } else {
                LearningReason::LearnedEstimate
            };
            admit = Some((reason, evidence));
        }
        Proposal::Fallback { mut evidence } => {
            if evidence.fallback_reason == Some(FallbackReason::UnderPredictionCritical) {
                if let Proposal::Learned { value, .. } = window {
                    evidence.window_before = Some(value.clamp(1, l0_window_bound(policy, class)));
                }
                evidence.window_after = Some(static_window);
                window = Proposal::Static;
            }
            learned.fallback = Some(evidence);
        }
    }
    match window {
        Proposal::Static => {}
        Proposal::Learned {
            value,
            mut evidence,
        } => {
            let bounded = value.clamp(1, l0_window_bound(policy, class));
            slot.window = bounded;
            evidence.window_after = Some(bounded);
            if evidence
                .window_before
                .is_some_and(|before| bounded < before)
            {
                learned.shrunk = Some(with_pressure(evidence.clone(), effective));
            }
            // POL-011: an explored window carries its budget; POL-014: a
            // window learned on another profile carries both profiles.
            let explored = evidence.exploration_budget_before.is_some();
            let rebased = evidence
                .host_profile
                .zip(evidence.learned_host_profile)
                .and_then(|(current, learned)| Treatment::of(current, learned).reason());
            match &mut admit {
                Some((_, estimate)) => {
                    estimate.window_before = evidence.window_before;
                    estimate.window_after = evidence.window_after;
                    estimate.exploration_budget_before = evidence.exploration_budget_before;
                    estimate.exploration_budget_after = evidence.exploration_budget_after;
                    estimate.host_profile = estimate.host_profile.or(evidence.host_profile);
                    estimate.learned_host_profile = estimate
                        .learned_host_profile
                        .or(evidence.learned_host_profile);
                }
                None if explored => admit = Some((LearningReason::Exploration, evidence)),
                None if rebased.is_some() => {
                    admit = rebased.map(|reason| (reason, evidence));
                }
                None if bounded > static_window => {
                    admit = Some((LearningReason::WindowGrown, evidence));
                }
                None => {}
            }
        }
        Proposal::Fallback { mut evidence } => {
            // A failure-rate or swap regression (POL-007) returns the whole
            // class to static L0: reservation and window. A rejected learned
            // estimate stays in the evidence. Critical underprediction, set
            // above, takes precedence.
            if learned.fallback.is_none() {
                if let Some((_, rejected)) = admit.take() {
                    restore_static(&mut evidence, &rejected, policy.class(class).reservation);
                }
                slot.reservation = policy.class(class).reservation;
                learned.fallback = Some(evidence);
            }
        }
    }
    if candidate.validate().is_err() {
        let mut learned = Learned::unchanged(policy);
        let evidence = fallback(signature, FallbackReason::InvalidLearnedPolicy);
        learned.fallback = Some(with_pressure(evidence, effective));
        learned.admit = Some((
            LearningReason::FallbackL0,
            learned.fallback.clone().expect("set above"),
        ));
        return learned;
    }
    // A learned grant recorded while the other proposal is in fallback keeps
    // that fallback's reason and window evidence (MTR-013, POL-004).
    if let (Some((_, recorded)), Some(fallen)) = (&mut admit, &learned.fallback) {
        recorded.fallback_reason = recorded.fallback_reason.or(fallen.fallback_reason);
        if recorded.window_after.is_none() {
            recorded.window_before = fallen.window_before;
            recorded.window_after = fallen.window_after;
        }
    }
    learned.policy = candidate;
    learned.fallback = learned.fallback.map(|e| with_pressure(e, effective));
    learned.admit = match (admit, &learned.fallback) {
        (Some((reason, evidence)), _) => Some((reason, with_pressure(evidence, effective))),
        (None, Some(evidence)) => Some((LearningReason::FallbackL0, evidence.clone())),
        (None, None) => None,
    };
    learned
}

/// Window fallback evidence that also names the rejected learned estimate,
/// with the static reservation as both its before and after value.
fn restore_static(evidence: &mut LearnedEvidence, rejected: &LearnedEvidence, fixed: Resources) {
    evidence.estimate_memory_bytes = rejected.estimate_memory_bytes;
    evidence.p95_memory_bytes = rejected.p95_memory_bytes;
    evidence.estimate_cpu_millis = rejected.estimate_cpu_millis;
    evidence.reservation_memory_before_bytes = Some(fixed.memory_bytes);
    evidence.reservation_memory_after_bytes = Some(fixed.memory_bytes);
    evidence.reservation_cpu_before_millis = Some(fixed.cpu_millis);
    evidence.reservation_cpu_after_millis = Some(fixed.cpu_millis);
}

fn class_slot(policy: &mut Policy, class: TrafficClass) -> &mut arc_traffic::ClassPolicy {
    match class {
        TrafficClass::Build => &mut policy.build,
        TrafficClass::Test => &mut policy.test,
        TrafficClass::Lint => &mut policy.lint,
        TrafficClass::Typecheck => &mut policy.typecheck,
    }
}

#[cfg(test)]
#[path = "admission_tests.rs"]
mod tests;
