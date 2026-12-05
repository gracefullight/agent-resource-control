//! One Browser Reaper pass through the shared GC ledger (SRS 12.7, 12.11).
//!
//! Recover rows a crash left in flight, read the recorded agent profiles
//! and the personal roots, decide each one off the writer, then record it
//! in one writer transaction: DISCOVERED -> protected (personal root,
//! `ownership_unverified`, path changed, owner session active, shared lease,
//! locked, open file, or `sweeper.browsers off`) or ELIGIBLE, and publish
//! the observation. In [`Mode::Sweep`] with deletion allowed each eligible
//! row is then claimed and removed on its own ([`super::delete`]).
use super::{
    facts::{self, Facts},
    store::{self, Profile, PERSONAL, PROFILE},
};
use crate::{
    db_worker::DbClient,
    sweep::{
        db, maintenance,
        owned::{self, OwnedGate},
        project::identity::{Node, NodeState},
        scan::{Attempt, Mode},
    },
};
use arc_ipc::sweep::{owned as reasons, GcState, RunResult, SweepKind};
use arc_storage::{
    gc_ledger::{
        self as ledger,
        observation::{self, Member, Scope},
        outcomes, Candidate, Discovery,
    },
    jobs::{JobError, JobResult},
};
use rusqlite::Connection;
use std::{path::Path, time::Instant};

pub(super) const KIND: SweepKind = SweepKind::Browser;
/// A dedicated profile a managed command created (PROVEN); the only class
/// `browser.profile.footprint_bytes` counts.
pub(super) const AGENT_CLASS: &str = "agent-owned";
/// A `--user-data-dir` the command reused but did not create: its origin is
/// UNKNOWN (SRS 12.4), so it is inventory only and never agent-owned.
const UNVERIFIED_CLASS: &str = "unverified";
const LEVEL_UNKNOWN: &str = "UNKNOWN";
const PERSONAL_CLASS: &str = "personal";

pub(super) fn now() -> u64 {
    crate::db_worker::jobs::now()
}

pub(super) struct Ctx<'a> {
    pub(super) client: &'a DbClient,
    pub(super) deadline: Instant,
    pub(super) background: bool,
}
impl Ctx<'_> {
    pub(super) async fn store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> JobResult<T> + Send + 'static,
    ) -> Result<T, &'static str> {
        let result = if self.background {
            maintenance(self.client, self.deadline, work).await?
        } else {
            db(self.client, self.deadline, work).await?
        };
        result.map_err(JobError::code)
    }
}

/// Run blocking filesystem and process reads off the async workers.
pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, &'static str> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| arc_ipc::sweep::ERROR_UNAVAILABLE)
}

/// A decided profile or personal root.
pub(super) struct Decision {
    pub(super) candidate: Candidate,
    pub(super) facts: Facts,
}

fn file(node: &Node) -> String {
    format!("{}:{}", node.device, node.inode)
}

fn masked(path: &str, home: Option<&Path>) -> String {
    let home = home.and_then(Path::to_str);
    crate::sweep::project::label(path, home)
}

/// The ledger candidate of a recorded profile. A profile some managed
/// command created keeps the type, identity, `device:inode` and PROVEN level
/// its births recorded and is `agent-owned`; one no command created (a
/// reused existing directory) is UNKNOWN and `unverified`, listed only as
/// protected `ownership_unverified`.
pub(super) fn candidate(profile: &Profile, facts: &Facts, home: Option<&Path>) -> Candidate {
    let (evidence, reason, class, level) = if profile.agent_owned() {
        (
            "managed --user-data-dir birth",
            "agent-owned browser profile of ended sessions",
            AGENT_CLASS,
            profile.level.as_str(),
        )
    } else {
        (
            "no creating managed birth",
            "reused browser profile of unknown origin",
            UNVERIFIED_CLASS,
            LEVEL_UNKNOWN,
        )
    };
    Candidate {
        kind: KIND,
        resource_type: PROFILE.into(),
        resource_identity: profile.resource_identity.clone(),
        canonical_path: Some(profile.node.path.clone()),
        canonical_file_identity: Some(file(&profile.node)),
        ownership_level: level.into(),
        ownership_evidence: evidence.into(),
        gc_reason: reason.into(),
        catalogue_class: class.into(),
        masked_path: masked(&profile.node.path, home),
        last_activity_at_ms: None,
        last_activity_evidence: format!(
            "{} lease holder(s)",
            profile.owners.max(profile.holders.len())
        ),
        estimated: true,
        estimated_bytes: facts.bytes,
    }
}

fn personal(node: &Node, home: Option<&Path>) -> Decision {
    Decision {
        candidate: Candidate {
            kind: KIND,
            resource_type: PERSONAL.into(),
            resource_identity: format!("{}:{}", file(node), node.path),
            canonical_path: Some(node.path.clone()),
            canonical_file_identity: Some(file(node)),
            ownership_level: "UNKNOWN".into(),
            ownership_evidence: "personal browser root".into(),
            gc_reason: "personal browser profile".into(),
            catalogue_class: PERSONAL_CLASS.into(),
            masked_path: masked(&node.path, home),
            last_activity_at_ms: None,
            last_activity_evidence: "never agent-owned".into(),
            estimated: true,
            estimated_bytes: None,
        },
        facts: Facts {
            state: NodeState::Same,
            lock: facts::Lock::Free,
            protection: Some(reasons::PROTECTION_PERSONAL_PROFILE),
            bytes: None,
        },
    }
}

/// Every decision of this pass, read off the writer.
async fn decide(ctx: &Ctx<'_>) -> Result<Vec<Decision>, &'static str> {
    let snapshot = ctx.store(|c| store::snapshot(c)).await?;
    let deadline = ctx.deadline;
    blocking(move || {
        let home = facts::home();
        let home = home.as_deref();
        let mut decisions: Vec<Decision> = facts::personal_roots(home)
            .iter()
            .map(|node| personal(node, home))
            .collect();
        for profile in &snapshot.profiles {
            let facts = facts::decide(profile, &snapshot, home, deadline, true);
            let candidate = candidate(profile, &facts, home);
            decisions.push(Decision { candidate, facts });
        }
        decisions
    })
    .await
}

/// (eligible ids to delete, candidates, protected, scan_only).
type Recorded = (Vec<String>, u64, u64, bool);

/// Record every decision and publish the observation in one transaction.
fn record(c: &mut Connection, decisions: &[Decision], mode: Mode) -> JobResult<Option<Recorded>> {
    let tx = c.transaction()?;
    let gate = owned::gate(&tx, KIND)?;
    if !gate.allows_scan() {
        return Ok(None);
    }
    let at = now();
    let (mut eligible, mut candidates, mut protected) = (Vec::new(), 0, 0);
    let mut members = Vec::new();
    for d in decisions {
        let c = &d.candidate;
        let current = ledger::find(&tx, &c.resource_type, &c.resource_identity)?;
        if current.as_ref().is_some_and(|row| row.state.in_flight()) {
            continue;
        }
        if d.facts.state == NodeState::Gone {
            // Gone without this kind deleting it: forget its size.
            let open = |row: &ledger::LedgerRow| {
                matches!(row.state, GcState::Discovered | GcState::Eligible)
            };
            if current.as_ref().is_some_and(open) {
                let mut gone = c.clone();
                gone.estimated_bytes = Some(0);
                ledger::discover(&tx, &gone, at)?;
            }
            continue;
        }
        let row = match ledger::discover(&tx, c, at)? {
            Discovery::Found(row) | Discovery::Refreshed(row) => row,
            _ => continue,
        };
        candidates += 1;
        let switch_off = match gate {
            OwnedGate::RecordOnly(reason) if reason == reasons::PROTECTION_BROWSERS_OFF => {
                Some(reasons::PROTECTION_BROWSERS_OFF)
            }
            _ => None,
        };
        if let Some(reason) = d.facts.protection.or(switch_off) {
            // MET-030: a discovery-time protected skip (personal profile,
            // unverified owner, switch OFF) records through the one point.
            let row = outcomes::skipped_protected(&tx, &row.id, reason, at)?;
            members.extend(Member::frozen(&row));
            protected += 1;
            continue;
        }
        if !ledger::eligible(&tx, &row.id, at)? {
            continue;
        }
        members.extend(ledger::get(&tx, &row.id)?.as_ref().and_then(Member::frozen));
        if mode == Mode::Sweep && gate.allows_deletion() {
            eligible.push(row.id);
        }
    }
    observation::publish(&tx, Scope::Owned(KIND), &members, at)?;
    tx.commit()?;
    let scan_only = matches!(gate, OwnedGate::RecordOnly(_));
    Ok(Some((eligible, candidates, protected, scan_only)))
}

/// One pass. A closed master switch skips the scope; [`Mode::Scan`] stops
/// after recording.
pub(super) async fn pass(ctx: &Ctx<'_>, mode: Mode) -> Result<(RunResult, Attempt), &'static str> {
    let mut result = RunResult::default();
    let gate = ctx.store(|c| owned::gate(c, KIND)).await?;
    if let OwnedGate::Closed(reason) = gate {
        result.gate = Some(reason.into());
        return Ok((result, Attempt::Skipped(reason)));
    }
    if mode == Mode::Sweep {
        super::recover::recover(ctx, &mut result).await?;
    }
    // A dead holder's lease is released before any decision (NFR-021).
    super::leases::reconcile(ctx).await?;
    let decisions = decide(ctx).await?;
    let Some((eligible, candidates, protected, scan_only)) =
        ctx.store(move |c| record(c, &decisions, mode)).await?
    else {
        return Ok((result, Attempt::Skipped("sweeper off")));
    };
    let observed = Attempt::Observed { repositories: 0 };
    if mode == Mode::Scan {
        return Ok((result, observed));
    }
    result.candidates += candidates;
    result.protected += protected;
    result.scan_only |= scan_only;
    result.gate = gate.reason().map(Into::into);
    for id in eligible {
        super::delete::delete(ctx, &id, &mut result).await?;
    }
    Ok((result, observed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_profile_a_command_created_is_agent_owned_and_proven() {
        let mut profile = Profile {
            resource_identity: "1:2:/p".into(),
            node: Node {
                path: "/p".into(),
                device: 1,
                inode: 2,
            },
            level: "PROVEN".into(),
            created: true,
            artifacts: Vec::new(),
            holders: Vec::new(),
            owners: 0,
        };
        let facts = Facts {
            state: NodeState::Same,
            lock: facts::Lock::Free,
            protection: None,
            bytes: Some(4096),
        };
        let created = candidate(&profile, &facts, None);
        assert_eq!(
            (
                created.catalogue_class.as_str(),
                created.ownership_level.as_str()
            ),
            (AGENT_CLASS, "PROVEN")
        );
        profile.level = "ATTESTED".into();
        assert_eq!(
            candidate(&profile, &facts, None).catalogue_class,
            AGENT_CLASS
        );
        // A merged owner of a weaker level keeps the profile inventory only.
        profile.level = "UNKNOWN".into();
        assert_eq!(
            candidate(&profile, &facts, None).catalogue_class,
            UNVERIFIED_CLASS
        );
        profile.level = "PROVEN".into();
        profile.created = false;
        let reused = candidate(&profile, &facts, None);
        assert_eq!(
            (
                reused.catalogue_class.as_str(),
                reused.ownership_level.as_str()
            ),
            (UNVERIFIED_CLASS, LEVEL_UNKNOWN)
        );
        assert_ne!(reused.catalogue_class, AGENT_CLASS);
    }
}
