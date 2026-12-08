use super::{get, matching_job, ordered_now, poll_with_proof, store, valid_now, JobResult};
use crate::jobs::{codec, JobError as E};
use crate::learning::foreground;
use arc_core::process_identity::{probe_live, IdentityStatus};
use arc_ipc::{
    jobs::{
        IdentityObservation, JobSnapshot, LifecycleReason as R, ObservationStatus as S,
        ObservationTarget as T, Phase, ProcessIdentity,
    },
    traffic::{JobRequest, JobResult as Reply, LineageContext, WaitReason},
};
use arc_policy::{
    DecisionKind as K, DecisionReason as D, EffectivePolicy, ObservationProvider, PolicyMode,
};
use arc_traffic::{decide, Active, Decision, Policy};
use rusqlite::{params, Connection};
mod claim;
use claim::claim;
mod grant;
mod long_lease;
/// Native liveness observation, collected outside the writer transaction.
#[derive(Debug, Clone)]
pub struct OwnerEvidence {
    identity: ProcessIdentity,
    status: IdentityStatus,
    meter: Option<Box<crate::job_meter::LineageEvidence>>,
}
impl OwnerEvidence {
    pub fn with_meter_evidence(mut self, evidence: crate::job_meter::LineageEvidence) -> Self {
        self.meter = Some(Box::new(evidence));
        self
    }
    pub fn gather(identity: &ProcessIdentity) -> Self {
        Self {
            meter: None,
            identity: identity.clone(),
            status: probe_live(identity),
        }
    }
    #[cfg(test)]
    pub(super) fn simulated(identity: &ProcessIdentity, status: IdentityStatus) -> Self {
        Self {
            meter: None,
            identity: identity.clone(),
            status,
        }
    }

    pub(super) fn verify(&self, identity: &ProcessIdentity) -> JobResult<()> {
        if self.identity != *identity {
            return Err(E::InvalidRequest);
        }
        if self.status != IdentityStatus::VerifiedMatch {
            return Err(E::IdentityUnavailable);
        }
        Ok(())
    }
}
#[path = "lineage_admission.rs"]
mod lineage;
pub(super) use lineage::validate_lineage;
pub use lineage::{
    lineage_anchors, lineage_snapshot, lineage_snapshots, LineageProof, LineageSnapshot,
};
/// Enqueue one eligible job and attempt its admission atomically. `new_context`
/// must be an unpredictable, freshly minted capability; it is only persisted on
/// a grant. A context supplied by the requester does not establish ancestry.
#[allow(clippy::too_many_arguments)]
pub fn enqueue_observed(
    connection: &mut Connection,
    request: &JobRequest,
    evidence: &OwnerEvidence,
    policy: &Policy,
    new_context: &LineageContext,
    proof: Option<&LineageProof>,
    now: u64,
    provider: &dyn ObservationProvider,
) -> JobResult<Reply> {
    enqueue_governed(
        connection,
        request,
        evidence,
        policy,
        new_context,
        proof,
        now,
        provider,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn enqueue_governed(
    connection: &mut Connection,
    request: &JobRequest,
    evidence: &OwnerEvidence,
    policy: &Policy,
    new_context: &LineageContext,
    proof: Option<&LineageProof>,
    now: u64,
    provider: &dyn ObservationProvider,
    negotiated: bool,
) -> JobResult<Reply> {
    valid_now(now, None)?;
    if !request.is_valid() {
        return Err(E::InvalidRequest);
    }
    let JobRequest::Enqueue {
        job_id,
        observer,
        classification,
        lineage_context,
        project,
        event,
        usage,
        scheduling,
    } = request
    else {
        return Err(E::InvalidRequest);
    };
    // The legacy Traffic operation never acquired this extension.
    if scheduling.is_some() && !negotiated {
        return Err(E::InvalidRequest);
    }
    if evidence.identity != *observer {
        return Err(E::InvalidRequest);
    }
    crate::policy::transaction(connection, provider, |tx, effective| {
        if let Some(e) = store::entry(tx, job_id)? {
            let job = matching_job(tx, job_id, observer)?;
            if job.classification != *classification
                || e.inherited != *lineage_context
                || super::fair_head::signal(tx, job_id)?
                    != scheduling.as_ref().map(|s| s.foreground)
            {
                return Err(E::Conflict);
            }
            let reply = try_grant(
                tx,
                &job,
                &e,
                Admission {
                    evidence,
                    policy,
                    context: new_context,
                    proof,
                    now,
                    effective,
                },
            )?;
            return Ok(reply);
        }
        if let Some(reply) = store::tombstone(tx, job_id, observer)? {
            return Ok(reply);
        }
        let collision: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE id=?1)",
            [job_id.as_str()],
            |r| r.get(0),
        )?;
        if collision {
            return Err(E::Conflict);
        }
        // Switch catalogue: a class whose detection switch is committed OFF
        // is not Traffic work; nothing is written, and `arcctl exec` records
        // it UNKNOWN/OBSERVE (`catalogue_switch`).
        if super::catalogue_switch::detection_off(tx, classification)? {
            return Ok(Reply::Bypassed {
                reason: arc_ipc::traffic::BypassReason::Unknown,
            });
        }
        match decide(*classification, Active::default(), policy, true)
            .map_err(|_| E::InvalidRequest)?
        {
            Decision::Bypass(reason) => return Ok(Reply::Bypassed { reason }),
            Decision::Admit { .. } | Decision::Lease { .. } => (),
            Decision::Wait(_) => return Err(E::InvalidRequest),
        }
        evidence.verify(observer)?;
        // A recorded hook event creates no job row, queue entry or reservation.
        if let Some(job_id) = crate::hook_event::duplicate(tx, job_id, event.as_ref(), now)? {
            return Ok(Reply::DuplicateDelivery { job_id });
        }
        let switch = crate::governor::get_switch(tx)?;
        let admits = switch.enabled
            && super::catalogue_switch::traffic_admits(tx, classification.classification)?;
        if !negotiated && !admits && proof.is_none() {
            return Ok(Reply::Bypassed {
                reason: arc_ipc::traffic::BypassReason::Unsupported,
            });
        }
        let job = JobSnapshot {
            job_id: job_id.clone(),
            phase: Phase::Registered,
            classification: *classification,
            observer: observer.clone(),
            observer_verified_at_ms: now,
            child: None,
            child_verified_at_ms: None,
            observation: IdentityObservation {
                target: T::Observer,
                status: S::VerifiedMatch,
                observed_at_ms: now,
                reason: R::RegisteredNotClaimed,
            },
            reason: R::RegisteredNotClaimed,
            outcome: None,
            registered_at_ms: now,
            launch_claimed_at_ms: None,
            completed_at_ms: None,
            updated_at_ms: now,
            revision: 1,
        };
        codec::write(tx, &job, true)?;
        super::super::transitions::audit_job(
            tx,
            crate::audit::Class::JobClassified,
            job_id,
            Some(serde_json::json!({"classification": job.classification})),
            now,
        )?;
        crate::hook_event::record(tx, job_id, event.as_ref())?;
        crate::jobs::usage_fields::record(tx, job_id, usage.as_ref(), project.as_ref())?;
        super::fair_head::record_signal(tx, job_id, scheduling.as_ref(), now)?;
        super::polish::record(tx, &job, scheduling.as_ref(), now)?;
        tx.execute(
            "UPDATE jobs SET enforcement='SCHEDULED', queue_at=?2 WHERE id=?1",
            params![job_id.as_str(), now as i64],
        )?;
        tx.execute("INSERT INTO traffic_entries(job_id,state,queued_at_ms,inherited_context,project_key) VALUES (?1,'QUEUED',?2,?3,?4)", params![job_id.as_str(), now as i64, lineage_context.as_ref().map(LineageContext::as_str), project.as_ref().map(|key| key.as_str())])?;
        super::super::transitions::audit_job(
            tx,
            crate::audit::Class::JobQueued,
            job_id,
            None,
            now,
        )?;
        if negotiated {
            tx.execute(
                "INSERT INTO governor_jobs(job_id,mode,switch_revision) VALUES(?1,'SCHEDULED',?2)",
                params![job_id.as_str(), switch.revision as i64],
            )?;
        }
        let e = store::entry(tx, job_id)?.ok_or(E::StorageFailure)?;
        let reply = try_grant(
            tx,
            &job,
            &e,
            Admission {
                evidence,
                policy,
                context: new_context,
                proof,
                now,
                effective,
            },
        )?;
        if let Some(proof) = &evidence.meter {
            let job = get(tx, job_id)?.ok_or(E::StorageFailure)?;
            crate::job_meter::bind(tx, &job, proof)?;
        }
        Ok(reply)
    })
}
/// Poll consumes no long-lived ticket: each attempt opens and closes one short
/// transaction. A returned grant is stable after lost replies and restarts.
/// The daemon must gather fresh owner evidence before each poll; queued jobs
/// require a verified matching identity before either waiting or admission.
pub fn poll(
    connection: &mut Connection,
    request: &JobRequest,
    evidence: &OwnerEvidence,
    policy: &Policy,
    new_context: &LineageContext,
    now: u64,
) -> JobResult<Reply> {
    poll_with_proof(
        connection,
        request,
        evidence,
        policy,
        new_context,
        None,
        now,
    )
}
/// Poll can discover the same verified ancestry as an enqueue, including for
/// protocol-1 clients that poll after sending a newly generated claim.
#[allow(clippy::too_many_arguments)]
pub fn poll_observed(
    connection: &mut Connection,
    request: &JobRequest,
    evidence: &OwnerEvidence,
    policy: &Policy,
    new_context: &LineageContext,
    proof: Option<&LineageProof>,
    now: u64,
    provider: &dyn ObservationProvider,
) -> JobResult<Reply> {
    valid_now(now, None)?;
    if !request.is_valid() {
        return Err(E::InvalidRequest);
    }
    let JobRequest::Poll { job_id, observer } = request else {
        return Err(E::InvalidRequest);
    };
    if evidence.identity != *observer {
        return Err(E::InvalidRequest);
    }
    crate::policy::transaction(connection, provider, |tx, effective| {
        let Some(e) = store::entry(tx, job_id)? else {
            return Ok(store::tombstone(tx, job_id, observer)?.unwrap_or(Reply::NotFound {}));
        };
        let job = matching_job(tx, job_id, observer)?;
        let reply = try_grant(
            tx,
            &job,
            &e,
            Admission {
                evidence,
                policy,
                context: new_context,
                proof,
                now,
                effective,
            },
        )?;
        if let Some(proof) = &evidence.meter {
            let job = get(tx, job_id)?.ok_or(E::StorageFailure)?;
            crate::job_meter::bind(tx, &job, proof)?;
        }
        Ok(reply)
    })
}
struct Admission<'a> {
    evidence: &'a OwnerEvidence,
    policy: &'a Policy,
    context: &'a LineageContext,
    proof: Option<&'a LineageProof>,
    now: u64,
    effective: &'a EffectivePolicy,
}
fn try_grant(
    connection: &Connection,
    job: &JobSnapshot,
    e: &store::Entry,
    mut admission: Admission<'_>,
) -> JobResult<Reply> {
    admission.now = ordered_now(admission.now, job)?;
    if !(e.state == "QUEUED"
        && admission.proof.is_some()
        && super::governor::disposition(connection, &job.job_id)?.is_none_or(|d| !d.unreserved))
        && super::governor::prepare(connection, &job.job_id, admission.now)?
    {
        // An eligibility reply is projected by the negotiated wrapper, never
        // mistaken for an actual permit or native launch release.
        return Ok(Reply::Queued {
            sequence: e.sequence,
            queued_at_ms: e.queued_at,
            reason: WaitReason::Fifo,
        });
    }
    let e = &store::entry(connection, &job.job_id)?.ok_or(E::StorageFailure)?;
    if e.state != "QUEUED" {
        let reply = store::result(connection, &job.job_id, job, e, WaitReason::Fifo)?;
        if matches!(e.state.as_str(), "RESERVED" | "RUNNING" | "RETAINED") {
            let (kind, reason) = if e.root.is_some() {
                (K::Reuse, D::ExistingReservation)
            } else if e.state == "RUNNING" || job.child.is_some() {
                (K::Preserve, D::Running)
            } else if admission.effective.mode == PolicyMode::MemoryHold {
                (K::Wait, D::MemoryPressure)
            } else {
                (K::Admit, D::Admitted)
            };
            crate::policy::fairness::keep(
                connection,
                &job.job_id,
                admission.effective,
                kind,
                reason,
                e.generation,
                admission.now,
            )?;
        }
        return Ok(reply);
    }
    admission.evidence.verify(&job.observer)?;
    valid_now(admission.now, Some(job))?;
    if let Some(proof) = admission.proof {
        validate_lineage(connection, proof, &job.observer)?;
        connection.execute("UPDATE traffic_entries SET state='RESERVED',granted_at_ms=?2,generation=?3,root_job_id=?4 WHERE job_id=?1 AND state='QUEUED'", params![job.job_id.as_str(), admission.now as i64, proof.generation as i64, proof.root_id.as_str()])?;
        let mut claimed = job.clone();
        claim(connection, &mut claimed, admission.now)?;
        let reused = store::entry(connection, &job.job_id)?.ok_or(E::StorageFailure)?;
        crate::policy::record(
            connection,
            &job.job_id,
            admission.effective,
            K::Reuse,
            D::ExistingReservation,
            Some(proof.generation),
            admission.now,
        )?;
        return store::result(connection, &job.job_id, &claimed, &reused, WaitReason::Fifo);
    }
    // Phase 4 traffic polish: supersession or coalescing (Lane A).
    if let Some(reply) =
        super::polish::queued(connection, job, e, admission.effective, admission.now)?
    {
        return Ok(reply);
    }
    if admission.effective.mode == PolicyMode::MemoryHold {
        crate::policy::record(
            connection,
            &job.job_id,
            admission.effective,
            K::Wait,
            D::MemoryPressure,
            None,
            admission.now,
        )?;
        return store::result(connection, &job.job_id, job, e, WaitReason::MemoryBudget);
    }
    // Phase 4 traffic polish: disk I/O pressure and resource conflicts (Lane B).
    if let Some(reply) =
        super::polish::hold(connection, job, e, admission.effective, admission.now)?
    {
        return Ok(reply);
    }
    if let Some(reply) = long_lease::try_grant(connection, job, e, &admission)? {
        return Ok(reply);
    }
    let active = store::active(connection)?;
    // Phase 4: the learned policy of this attempt, then Lane A's foreground
    // headroom (POL-008), kept only for jobs that are not verified foreground.
    let (effective, now) = (admission.effective, admission.now);
    let learned =
        crate::learning::admission::apply(connection, job, admission.policy, effective, now)?;
    let fg = |id: &str| foreground::headroom(connection, &learned, id, admission.policy, now);
    let (policy, policy_of) = (&fg(job.job_id.as_str())?, &mut |id: &str| fg(id));
    let head = super::fair_head::select(connection, active, policy_of, now)?;
    let is_head = head.sequence == e.sequence;
    match decide(job.classification, active, policy, is_head).map_err(|_| E::InvalidRequest)? {
        Decision::Wait(reason) => {
            grant::wait(connection, job, e, &admission, &learned, &head, reason)
        }
        Decision::Bypass(_) | Decision::Lease { .. } => Err(E::StorageFailure),
        Decision::Admit { class, reservation } => {
            let (_, config) = store::policy_class(class, policy);
            if config.reservation != reservation {
                return Err(E::StorageFailure);
            }
            grant::admit(connection, job, e, &admission, &learned, &head, class)
        }
    }
}
