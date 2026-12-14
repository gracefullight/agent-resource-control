//! The birth-observation registry of the ownership-proven kinds
//! (owned-resources contract, wave 1; SRS 12.4).
//!
//! A *birth* is what a managed route saw when an ARC-tracked command created
//! a resource: the argv, cwd, exit status, the command's PID and start time,
//! the UID, the executable, the tracked session and its lease. Lanes register
//! one [`Recognizer`] each (Lane A `git worktree add`, Lane B
//! `--user-data-dir`, Lane C launch-descendant attribution); the routes call
//! [`interested`] before the spawn (cheap, argv only) and [`observe`] after
//! the command exits. Each recognized [`BirthClaim`] is sent to the daemon
//! as one [`BirthReport`] (`sweep.birth`) and recorded in `resource_objects`,
//! `resource_leases` and `resource_births` (migration 0016).
//!
//! Path names (`.claude`, `playwright`) and executable names are never
//! evidence: a claim's ownership level is `PROVEN` only for a managed birth
//! joined to OS identity and path, `ATTESTED` only with two independent
//! sources. The daemon accepts a report only from the live wrapper that ran
//! the job (peer PID and identity equal `observer`, job recorded for it).
//!
//! Conversation-cache contract: [`BirthEvent::record_path`] is the
//! `/.vol/<device>/<inode>` identity path of the conversation record an
//! installed vendor hook observed (resolved from the hook payload's
//! documented `transcript_path`, which is never forwarded because its file
//! name can be the raw session id), carried as the hidden
//! `hook-exec --arc-record <PATH>` option and set only on the hook route.
//! It is copied to [`BirthReport::record_path`] only for a `conversation`
//! claim. The `cache` and `conversation` recognizers (Lane B, Lane A) are
//! registered like the others; [`Recognizer::interested_in`] lets a
//! recognizer that keys on the record path rather than the argv opt in.
use super::{decode, SweepKind, MAX_REQUEST_BYTES, MAX_RESULT_BYTES};
use crate::{
    jobs::{JobId, ProcessIdentity},
    ERROR_INVALID_REQUEST,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{ffi::OsString, path::Path};

/// CLI -> daemon: record one recognized birth.
pub const OPERATION_BIRTH: &str = "sweep.birth";
pub const LEVEL_PROVEN: &str = "PROVEN";
pub const LEVEL_ATTESTED: &str = "ATTESTED";
pub const MAX_TEXT_BYTES: usize = 4096;
pub const MAX_EVIDENCE: usize = 8;

/// The managed route that observed the birth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BirthSource {
    /// `arcctl exec`.
    Exec,
    /// `arcctl hook-exec` (the installed vendor hook route).
    HookExec,
    /// `arcctl launch` (Managed Launcher session).
    Launch,
}
impl BirthSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exec => "exec",
            Self::HookExec => "hook_exec",
            Self::Launch => "launch",
        }
    }
}

/// What a managed route observed about one command, in process only.
#[derive(Debug, Clone, Copy)]
pub struct BirthEvent<'a> {
    pub source: BirthSource,
    pub argv: &'a [OsString],
    pub cwd: Option<&'a Path>,
    /// The exit code; `None` when signalled or unknown.
    pub exit_code: Option<i32>,
    /// The command's PID and start time (`start_token`).
    pub process: Option<&'a ProcessIdentity>,
    pub uid: u32,
    pub executable: Option<&'a Path>,
    pub job_id: &'a JobId,
    /// The tracked session (the run's opaque session key), if any.
    pub session_key: Option<&'a str>,
    /// The tracked lease the run holds, if any.
    pub lease_id: Option<&'a str>,
    /// The `/.vol/<device>/<inode>` identity path of the conversation record
    /// the installed hook observed (hook route only, absolute); `None` on
    /// every other route.
    pub record_path: Option<&'a Path>,
}

/// One resource a recognizer attributes to the observed command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BirthClaim {
    /// `resource_objects.resource_type`, e.g. `git_worktree`.
    pub resource_type: String,
    /// The unique identity key within the type (canonical path or PID key).
    pub resource_identity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_path: Option<String>,
    /// `device:inode` of the canonical object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_file_identity: Option<String>,
    /// A process the resource belongs to (browser PID and start time).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<ProcessIdentity>,
    /// [`LEVEL_PROVEN`] or [`LEVEL_ATTESTED`].
    pub ownership_level: String,
    /// Bounded evidence labels (never a raw argument or path).
    pub evidence: Vec<String>,
}

/// A lane's recognizer. Both methods must be cheap and side-effect free;
/// the route never fails a run because of a recognizer.
pub trait Recognizer: Sync {
    fn kind(&self) -> SweepKind;
    /// Whether this argv may produce a birth; decides capture before spawn.
    fn interested(&self, argv: &[OsString]) -> bool;
    /// The resources the exited command created, if any.
    fn recognize(&self, event: &BirthEvent<'_>) -> Vec<BirthClaim>;
    /// Whether this exited command is for this recognizer; defaults to
    /// [`Self::interested`] on its argv. A recognizer keyed on the
    /// observed record path (conversation) overrides it.
    fn interested_in(&self, event: &BirthEvent<'_>) -> bool {
        self.interested(event.argv)
    }
    /// The resources this command already started, claimed from the live
    /// child right after its spawn. Default: none; a resource that exists only
    /// once the command exits (its working tree, its transcript) is claimed by
    /// [`Self::recognize`] instead.
    fn started(&self, event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        let _ = event;
        Vec::new()
    }
}

/// Run every interested recognizer on the live child right after its spawn.
pub fn observe_started(
    event: &BirthEvent<'_>,
    recognizers: &[&dyn Recognizer],
) -> Vec<(SweepKind, BirthClaim)> {
    recognizers
        .iter()
        .filter(|r| r.kind().is_owned() && r.interested_in(event))
        .flat_map(|r| r.started(event).into_iter().map(|c| (r.kind(), c)))
        .collect()
}

/// True when any registered recognizer wants this argv observed.
pub fn interested(argv: &[OsString], recognizers: &[&dyn Recognizer]) -> bool {
    recognizers.iter().any(|r| r.interested(argv))
}

/// Run every interested recognizer; owned kinds only.
pub fn observe(
    event: &BirthEvent<'_>,
    recognizers: &[&dyn Recognizer],
) -> Vec<(SweepKind, BirthClaim)> {
    recognizers
        .iter()
        .filter(|r| r.kind().is_owned() && r.interested_in(event))
        .flat_map(|r| r.recognize(event).into_iter().map(|c| (r.kind(), c)))
        .collect()
}

/// The `sweep.birth` payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BirthReport {
    pub kind: SweepKind,
    pub source: BirthSource,
    pub job_id: JobId,
    /// The reporting wrapper; must be the connection's peer.
    pub observer: ProcessIdentity,
    pub claim: BirthClaim,
    pub uid: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub observed_at_ms: u64,
    /// The hook-observed `/.vol/<device>/<inode>` identity path of a
    /// `conversation` claim (absolute);
    /// absent for every other kind. Never stored beside conversation text:
    /// the record's path lives in `resource_objects` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_path: Option<String>,
    /// `Some(true)` for the claim a managed child made by starting: it is sent
    /// while the child still runs, carries no exit status and leaves its lease
    /// open. Absent for a claim made from the command's record after it exited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_open: Option<bool>,
}

/// The `sweep.birth` result: the `resource_objects` row the birth joined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BirthResult {
    pub resource_id: String,
}

fn text(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_TEXT_BYTES && !value.chars().any(char::is_control)
}

impl BirthReport {
    pub fn is_valid(&self) -> bool {
        let c = &self.claim;
        self.kind.is_owned()
            && self.observed_at_ms <= crate::jobs::MAX_TIMESTAMP
            && text(&c.resource_type)
            && text(&c.resource_identity)
            && [&c.canonical_path, &c.canonical_file_identity]
                .into_iter()
                .chain([&self.executable, &self.session_key, &self.lease_id])
                .all(|v| v.as_deref().is_none_or(text))
            && c.canonical_path
                .as_deref()
                .is_none_or(|p| p.starts_with('/'))
            && self.record_path.as_deref().is_none_or(|p| {
                self.kind == SweepKind::Conversation && text(p) && p.starts_with('/')
            })
            && [LEVEL_PROVEN, LEVEL_ATTESTED].contains(&c.ownership_level.as_str())
            && c.evidence.len() <= MAX_EVIDENCE
            && c.evidence.iter().all(|e| text(e) && e.len() <= 128)
            // An open lease belongs to a child that is still running.
            && (self.lease_open != Some(true) || self.exit_code.is_none())
    }
}

pub fn decode_birth(payload: &Value) -> Result<BirthReport, &'static str> {
    let report: BirthReport = decode(payload, MAX_REQUEST_BYTES)?;
    report
        .is_valid()
        .then_some(report)
        .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_birth_result(value: &Value) -> Result<BirthResult, &'static str> {
    let result: BirthResult = decode(value, MAX_RESULT_BYTES)?;
    text(&result.resource_id)
        .then_some(result)
        .ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
#[path = "birth_tests.rs"]
mod tests;
