//! The Reaper as the production `sweeper.processes` pass (owned-resources
//! Lane C). `crate::sweep::process` calls [`run`] on `sweep run --now`,
//! `sweep scan` and the sweep cadence, without `ARC_REAPER`.
//!
//! Only children that registered a wrapper capability are considered: a
//! running job without one is never a candidate and is not recorded here.
//! A child whose job completed without a claim is released silently (its
//! wrapper is gone; nothing could be signalled). A scan evaluates the same
//! validators on fresh evidence and records nothing but ledger rows; a
//! sweep runs [`super::Pass::consider`] unchanged, with each decision
//! mirrored on the process ledger. [`pending`] lets the cadence stay inert:
//! it reads only this daemon's memory and native process state.
use super::{
    evidence,
    registry::{Capability, Registry},
    terminate, validate, Pass, Policy,
};
use crate::sweep::{
    process::{exec, Ctx, Mode, Tally},
    start_guard,
};
use arc_core::process_identity::IdentityStatus;
use arc_ipc::jobs::JobId;
use arc_storage::reaper::{DecisionState, STATE_TERMINATING};
use std::sync::Mutex;

/// Candidates considered in one pass.
const BATCH: usize = 64;

/// Install this kind's hooks; called by `reaper::start` without the
/// explicit fixture policy (whose own loop owns the managed children).
pub(super) fn install() {
    crate::sweep::process::install_exec(crate::sweep::process::ExecHooks {
        pending,
        run: |ctx, tally| Box::pin(run(ctx, tally)),
    });
}

/// Whether a registered child can need a pass: a signal outstanding, or its
/// wrapper or owner session observed ended. Memory and native reads only.
fn pending() -> bool {
    terminate::registry().is_some_and(|registry| registry.any(due))
}

/// A child a scheduled pass must look at: a signal outstanding, or its
/// wrapper or owner session observed ended. A child of an open session is
/// considered only by an explicit `sweep run --now` or `sweep scan`.
fn due(c: &Capability) -> bool {
    c.term_sent_at_ms.is_some()
        || evidence::live(&c.observer) != IdentityStatus::VerifiedMatch
        || evidence::session(c) == evidence::Session::Ended
}

/// The sweep kind's hooks into one Reaper pass.
pub(crate) struct Sweep<'a> {
    ctx: &'a Ctx<'a>,
    tally: &'a Mutex<Tally>,
}

impl Sweep<'_> {
    pub(super) async fn mirror(
        &self,
        job: &JobId,
        state: DecisionState,
        reason: &'static str,
        capability: Option<&Capability>,
    ) {
        let step = exec::step(state, reason);
        exec::mirror(self.ctx, job, step, child(capability), self.tally).await;
    }
    pub(super) async fn begin(
        &self,
        job: &JobId,
        capability: &Capability,
    ) -> Result<(), &'static str> {
        exec::begin(self.ctx, job, child(Some(capability)), self.tally).await
    }
    /// The kind's gate read again right before a SIGKILL request.
    pub(super) async fn escalate(&self) -> Result<(), &'static str> {
        exec::escalate(self.ctx).await
    }
}

/// The child's PID and the version ranking signal, for the ledger row.
fn child(capability: Option<&Capability>) -> exec::Child {
    exec::Child {
        pid: capability.map(|c| c.child.process.pid),
        older: capability.is_some_and(evidence::older_version),
    }
}

/// One pass of this kind over the registered managed children.
async fn run(ctx: &Ctx<'_>, tally: &Mutex<Tally>) {
    let Some(registry) = terminate::registry() else {
        return;
    };
    // Zero registered children: no writer admission, no wrapper round trip.
    if !registry.any(|_| true) {
        return;
    }
    if !start_guard::loaded() {
        let _ = ctx
            .store(|c| {
                start_guard::load(c);
                Ok(())
            })
            .await;
    }
    let now = ctx.now;
    let Ok(mut candidates) = ctx
        .store(move |c| arc_storage::reaper::inventory(c, now, BATCH))
        .await
    else {
        return;
    };
    // Ranking only: a child running an older executable version goes first.
    candidates.sort_by_key(|candidate| {
        !registry
            .get(&candidate.job.job_id)
            .is_some_and(|c| evidence::older_version(&c))
    });
    let pass = Pass {
        client: ctx.client,
        registry: &registry,
        policy: &Policy::PROCESS,
        now_ms: now,
        sweep: Some(Sweep { ctx, tally }),
    };
    for candidate in &candidates {
        let Some(resource) = &candidate.resource else {
            continue;
        };
        let job_id = &candidate.job.job_id;
        let terminating = resource.state == STATE_TERMINATING;
        let capability = registry.get(job_id);
        let wrapper_gone = evidence::live(&candidate.job.observer) == IdentityStatus::Missing;
        if !terminating
            && (candidate.job.outcome.is_some() || (capability.is_none() && wrapper_gone))
        {
            exec::release(ctx, job_id).await;
            registry.remove(job_id);
            continue;
        }
        if capability.is_none() && !terminating {
            continue;
        }
        // The cadence never touches a child of an open session.
        if ctx.background && !terminating && !capability.as_ref().is_some_and(due) {
            continue;
        }
        match ctx.mode {
            Mode::Scan => assess(ctx, tally, &registry, candidate).await,
            Mode::Sweep => pass.consider(candidate).await,
        }
        tokio::task::yield_now().await;
    }
}

/// `sweep scan`: the validators on fresh evidence, recorded on the ledger
/// only (no Reaper decision, no wrapper round trip, no session write).
async fn assess(
    ctx: &Ctx<'_>,
    tally: &Mutex<Tally>,
    registry: &Registry,
    candidate: &arc_storage::reaper::Candidate,
) {
    let Some(capability) = registry.get(&candidate.job.job_id) else {
        return;
    };
    let mut resource = candidate.resource.clone();
    if let Some(resource) = resource.as_mut() {
        if resource.session_ended_at_ms.is_none()
            && evidence::session(&capability) == evidence::Session::Ended
        {
            resource.session_ended_at_ms = Some(ctx.now);
            resource.active_references = resource.active_references.saturating_sub(1);
        }
    }
    let facts = validate::Facts {
        job: &candidate.job,
        resource: resource.as_ref(),
        capability: Some(&capability),
        now_ms: ctx.now,
        policy: &Policy::PROCESS,
    };
    let step = match validate::validate(&facts) {
        Ok(()) => exec::Step::Eligible,
        Err((state, reason)) => exec::step(state, reason),
    };
    exec::mirror(
        ctx,
        &candidate.job.job_id,
        step,
        child(Some(&capability)),
        tally,
    )
    .await;
}
