//! One Conversation GC pass through the shared GC ledger (SRS 12.8, 12.11).
//!
//! Recover rows a crash left in flight, read the hook-observed records,
//! decide each one off the writer ([`super::facts`]), then record it in one
//! writer transaction: its metadata in `conversation_records`, DISCOVERED ->
//! protected through `gc_ledger::outcomes::skipped_protected` (or
//! `sweeper.conversations off`) or ELIGIBLE, and publish the observation. In
//! [`Mode::Sweep`] with deletion allowed each eligible row is then claimed
//! and deleted on its own ([`super::delete`]).
use super::{
    facts::{self, Facts, FileState},
    format,
    store::{self, Record, RECORD},
};
use crate::{
    db_worker::DbClient,
    sweep::{
        db, internal_limits, maintenance,
        owned::{self, OwnedGate},
        project::inactivity::ProcessActivity,
        scan::{Attempt, Mode},
    },
};
use arc_ipc::sweep::{owned as reasons, GcState, RunResult, SweepKind};
use arc_storage::{
    conversation_records,
    gc_ledger::{
        self as ledger,
        observation::{self, Member, Scope},
        outcomes, Candidate, Discovery,
    },
    jobs::{JobError, JobResult},
};
use rusqlite::Connection;
use std::time::Instant;

pub(super) const KIND: SweepKind = SweepKind::Conversation;
/// A record every birth of which came through the installed hook route.
const PROVEN_CLASS: &str = "hook-observed";
/// A record without that observation: inventory only, never deleted.
const UNVERIFIED_CLASS: &str = "unverified";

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

/// A decided record.
pub(super) struct Decision {
    pub(super) record: Record,
    pub(super) candidate: Candidate,
    pub(super) facts: Facts,
}

/// The ledger candidate of a record.
pub(super) fn candidate(record: &Record, facts: &Facts) -> Candidate {
    let proven = record.hooked && record.level == "PROVEN";
    let (evidence, class, level) = if proven {
        (
            "installed hook observed vendor, session and record path",
            PROVEN_CLASS,
            record.level.as_str(),
        )
    } else {
        ("no complete hook observation", UNVERIFIED_CLASS, "UNKNOWN")
    };
    Candidate {
        kind: KIND,
        resource_type: RECORD.into(),
        resource_identity: record.resource_identity.clone(),
        canonical_path: Some(record.node.path.clone()),
        canonical_file_identity: Some(format!("{}:{}", record.node.device, record.node.inode)),
        ownership_level: level.into(),
        ownership_evidence: evidence.into(),
        gc_reason: "local chat record of an ended session past its retention".into(),
        catalogue_class: class.into(),
        masked_path: super::locate::display(&record.node, facts.current.as_deref()),
        last_activity_at_ms: Some(facts.last_activity_ms),
        last_activity_evidence: format!(
            "record modified or hook-observed; format {}",
            format::version(facts.format)
        ),
        estimated: true,
        estimated_bytes: Some(facts.allocated_bytes),
    }
}

/// Every decision of this pass, read off the writer.
async fn decide(ctx: &Ctx<'_>) -> Result<Vec<Decision>, &'static str> {
    let records = ctx.store(|c| store::snapshot(c)).await?;
    blocking(move || {
        let activity = ProcessActivity::capture();
        let (now_ms, ttl) = (
            crate::sweep::cadence_now_ms(),
            internal_limits::current().conversation_ttl_ms,
        );
        records
            .into_iter()
            .map(|record| {
                let facts = facts::decide(&record, &activity, now_ms, ttl);
                let candidate = candidate(&record, &facts);
                Decision {
                    record,
                    candidate,
                    facts,
                }
            })
            .collect()
    })
    .await
}

/// Keep the record's metadata (no text, no path).
fn keep_metadata(c: &Connection, d: &Decision) -> JobResult<()> {
    let Some(session_key) = d.record.session_key.clone() else {
        return Ok(());
    };
    conversation_records::upsert(
        c,
        &conversation_records::Record {
            resource_id: d.record.resource_id.clone(),
            session_key,
            record_fingerprint: d.facts.fingerprint(&d.record.node),
            size_bytes: d.facts.size_bytes,
            last_activity_at_ms: d.facts.last_activity_ms,
            vendor_format_version: format::version(d.facts.format).into(),
        },
    )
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
        if d.facts.state == FileState::Gone {
            let open = |row: &ledger::LedgerRow| {
                matches!(row.state, GcState::Discovered | GcState::Eligible)
            };
            if let Some(row) = current.as_ref().filter(|row| open(row)) {
                let mut gone = c.clone();
                gone.estimated_bytes = Some(0);
                // Keep the directory shown while the record existed.
                gone.masked_path.clone_from(&row.masked_path);
                ledger::discover(&tx, &gone, at)?;
            }
            continue;
        }
        keep_metadata(&tx, d)?;
        let row = match ledger::discover(&tx, c, at)? {
            Discovery::Found(row) | Discovery::Refreshed(row) => row,
            _ => continue,
        };
        candidates += 1;
        let switch_off = match gate {
            OwnedGate::RecordOnly(reason) if reason == reasons::PROTECTION_CONVERSATIONS_OFF => {
                Some(reason)
            }
            _ => None,
        };
        if let Some(reason) = d.facts.protection.or(switch_off) {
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
    use crate::sweep::project::identity::Node;

    #[test]
    fn only_a_hook_observed_proven_record_is_a_proven_candidate() {
        let record = Record {
            resource_id: "r".into(),
            resource_identity: "1:2".into(),
            node: Node {
                path: "/.vol/1/2".into(),
                device: 1,
                inode: 2,
            },
            level: "PROVEN".into(),
            hooked: true,
            vendor: Some("claude-code".into()),
            session_key: Some("a".repeat(64)),
            observed_at_ms: 1,
            processes: Vec::new(),
            running: Vec::new(),
        };
        let facts = Facts {
            state: FileState::Same,
            format: format::Format::Supported(format::CLAUDE_CODE_V1),
            size_bytes: 10,
            allocated_bytes: 4096,
            mtime_ms: 1,
            last_activity_ms: 1,
            protection: None,
            current: None,
        };
        let proven = candidate(&record, &facts);
        assert_eq!(
            (
                proven.catalogue_class.as_str(),
                proven.ownership_level.as_str()
            ),
            (PROVEN_CLASS, "PROVEN")
        );
        assert_eq!(proven.resource_type, RECORD);
        let partial = Record {
            hooked: false,
            ..record
        };
        let unverified = candidate(&partial, &facts);
        assert_eq!(
            (
                unverified.catalogue_class.as_str(),
                unverified.ownership_level.as_str()
            ),
            (UNVERIFIED_CLASS, "UNKNOWN")
        );
    }
}
