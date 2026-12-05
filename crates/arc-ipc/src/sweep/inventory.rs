//! Headless scan and candidate inventory (`sweep.scan`, `sweep.inventory`).
//!
//! Frozen by the headless-Sweeper contract. A *scope* is one registered
//! Project root (shown by its masked path), the local Docker engine
//! ([`DOCKER_SCOPE`]) or the one scope of an owned kind
//! ([`super::owned::scope_id`]). An *observation* is one completed discovery of one
//! scope: the exact set of candidates it found, protected ones included,
//! published atomically with its time. The inventory and the
//! `gc.candidates.count` metric read the same latest observation of each
//! current scope; a skipped or unavailable attempt never replaces or clears
//! it, and ledger history the observation did not refresh is not a member.
//!
//! Phase-3-closeout contract (wave 1): an entry lists its owner sessions
//! ([`candidate`], Lane A) and, for a Docker container, its origin and
//! anonymous volumes ([`super::docker::CandidateOrigin`], Lane B); a scan
//! result may list members in detail ([`ScanResult::entries`]). All are
//! omitted when empty.
use super::{decode, docker, GcState, SweepKind, MAX_REQUEST_BYTES, MAX_RESULT_BYTES};
use crate::ERROR_INVALID_REQUEST;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

pub mod candidate;
pub use candidate::{CandidateOwner, LeaseState};

/// The metric name carried by [`InventoryResult::candidates_count`].
pub const METRIC_CANDIDATES_COUNT: &str = "gc.candidates.count";
/// The scope name of the local Docker engine.
pub const DOCKER_SCOPE: &str = "docker";
pub const MAX_INVENTORY_ENTRIES: u32 = 200;
pub const DEFAULT_INVENTORY_ENTRIES: u32 = 50;
pub const MAX_SCOPES: usize = 128;
pub const MAX_DISPLAY_BYTES: usize = 256;
pub const MAX_DETAIL_BYTES: usize = 128;

/// Bound a masked display string on a UTF-8 boundary. Control characters
/// become spaces so the text is safe to print and JSON escapes at most double
/// the byte count. Use after masking, never on a raw path.
pub fn display_text(text: &str) -> String {
    if text.len() <= MAX_DISPLAY_BYTES {
        return text.replace(char::is_control, " ");
    }
    let end = text.floor_char_boundary(MAX_DISPLAY_BYTES - '…'.len_utf8());
    format!("{}…", text[..end].replace(char::is_control, " "))
}

/// One request-local scan of one kind; both kinds are separate requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanRequest {
    pub kind: SweepKind,
}

/// The state of a scope (or, in [`ScanResult`], of the requested kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationState {
    /// A completed discovery published this scope's membership at
    /// `observed_at_ms`; zero candidates is a valid observation.
    Observed,
    /// The kind has no scope to scan (no registered root; for an owned kind,
    /// no recorded managed birth). Scan result only.
    Empty,
    /// The scope exists and was not scanned: `reason` is `paused`,
    /// `governor off`, `sweeper off` or `switch off`.
    Skipped,
    /// A scan was attempted and could not complete (Docker unavailable or
    /// incompatible, root identity changed, writer busy); `reason` names it.
    Unavailable,
    /// The scope exists and has never been observed. Inventory only.
    Unscanned,
}

/// One scope's state and its latest completed observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeObservation {
    pub kind: SweepKind,
    /// The Project registration ID, or [`DOCKER_SCOPE`].
    pub scope_id: String,
    /// The masked display label. Labels need not be unique.
    pub scope: String,
    pub state: ObservationState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When the counted observation completed; `None` when never observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at_ms: Option<u64>,
    /// Members of that observation, protected and scan-only ones included.
    pub candidates: u64,
    /// The members recorded with a protection reason.
    pub protected: u64,
    /// Sum of the members' known estimated sizes.
    pub estimated_bytes: u64,
}

/// Summary of scopes beyond [`MAX_SCOPES`]. For a scan only newly observed
/// omitted scopes contribute figures. For inventory all retained observations
/// in the omitted scopes contribute.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OmittedScopes {
    pub count: u64,
    pub candidates: u64,
    pub protected: u64,
    pub estimated_bytes: u64,
}

/// The outcome of one `sweep.scan`. `candidates`, `protected` and
/// `estimated_bytes` sum the scopes this request observed; a skipped or
/// unavailable scope reports its retained observation's figures, which are
/// not added to the totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScanResult {
    pub state: ObservationState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at_ms: Option<u64>,
    pub scopes: Vec<ScopeObservation>,
    pub omitted_scopes: OmittedScopes,
    pub repositories: u64,
    pub candidates: u64,
    pub protected: u64,
    pub estimated_bytes: u64,
    /// Members of the observed scopes reported in detail, in inventory
    /// entry order, at most [`MAX_INVENTORY_ENTRIES`] (Lane A fills it with
    /// its merged candidates); omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<InventoryEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InventoryRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SweepKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}
impl InventoryRequest {
    pub fn is_valid(&self) -> bool {
        self.limit
            .is_none_or(|limit| (1..=MAX_INVENTORY_ENTRIES).contains(&limit))
    }
    pub fn limit(&self) -> u32 {
        self.limit.unwrap_or(DEFAULT_INVENTORY_ENTRIES)
    }
}

/// One member with its discovery-time state and protection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InventoryEntry {
    pub kind: SweepKind,
    pub scope_id: String,
    pub resource_type: String,
    pub catalogue_class: String,
    pub masked_path: String,
    pub state: GcState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity_at_ms: Option<u64>,
    pub estimated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_bytes: Option<u64>,
    /// The candidate's owner sessions (SWP-024); omitted when none is listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<CandidateOwner>,
    /// A Docker container ARC created (SWP-025); omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<docker::CandidateOrigin>,
    /// The anonymous volumes recorded with that container.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anonymous_volumes: Vec<String>,
}

/// The bounded inventory. `candidates_count` (`gc.candidates.count`) is the
/// sum across all current scopes, including omitted scopes. `entries` holds
/// up to `limit` members of the displayed scopes, ordered by kind, scope ID,
/// bounded masked path, resource type and ledger row ID (a tie-breaker).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InventoryResult {
    #[serde(rename = "gc.candidates.count")]
    pub candidates_count: u64,
    pub scopes: Vec<ScopeObservation>,
    pub omitted_scopes: OmittedScopes,
    pub entries: Vec<InventoryEntry>,
}

pub fn decode_scan(payload: &Value) -> Result<ScanRequest, &'static str> {
    decode(payload, MAX_REQUEST_BYTES)
}

type Totals = [u64; 3];

fn add_totals(lhs: Totals, rhs: Totals) -> Option<Totals> {
    Some([
        lhs[0].checked_add(rhs[0])?,
        lhs[1].checked_add(rhs[1])?,
        lhs[2].checked_add(rhs[2])?,
    ])
}

fn bounded(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn detail(value: Option<&str>) -> bool {
    value.is_none_or(|value| bounded(value, MAX_DETAIL_BYTES))
}

fn valid_scope(scope: &ScopeObservation) -> bool {
    let identity = match scope.kind {
        SweepKind::Project => {
            scope.scope_id.len() == 32
                && scope
                    .scope_id
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        }
        SweepKind::Docker => scope.scope_id == DOCKER_SCOPE && scope.scope == DOCKER_SCOPE,
        SweepKind::Worktree
        | SweepKind::Browser
        | SweepKind::Process
        | SweepKind::Conversation
        | SweepKind::Cache => super::owned::scope_id(scope.kind)
            .is_some_and(|id| scope.scope_id == id && scope.scope == id),
    };
    let figures = scope.protected <= scope.candidates
        && (scope.candidates != 0 || scope.estimated_bytes == 0)
        && (scope.observed_at_ms.is_some() || scope.candidates == 0);
    identity
        && figures
        && bounded(&scope.scope, MAX_DISPLAY_BYTES)
        && detail(scope.reason.as_deref())
        && match scope.state {
            ObservationState::Observed => scope.observed_at_ms.is_some() && scope.reason.is_none(),
            ObservationState::Skipped | ObservationState::Unavailable => scope.reason.is_some(),
            ObservationState::Unscanned => scope.observed_at_ms.is_none() && scope.reason.is_none(),
            ObservationState::Empty => false,
        }
}

fn valid_scopes(scopes: &[ScopeObservation], omitted: &OmittedScopes) -> bool {
    scopes.len() <= MAX_SCOPES
        && omitted.count.checked_add(scopes.len() as u64).is_some()
        && (omitted.count == 0 || scopes.len() == MAX_SCOPES)
        && (omitted.count != 0 || *omitted == OmittedScopes::default())
        && omitted.protected <= omitted.candidates
        && (omitted.candidates != 0 || omitted.estimated_bytes == 0)
        && scopes.iter().all(valid_scope)
        && scopes.windows(2).all(|pair| {
            (pair[0].kind.as_str(), &pair[0].scope_id) < (pair[1].kind.as_str(), &pair[1].scope_id)
        })
}

fn totals<'a>(
    mut scopes: impl Iterator<Item = &'a ScopeObservation>,
    omitted: &OmittedScopes,
) -> Option<Totals> {
    scopes.try_fold(
        [
            omitted.candidates,
            omitted.protected,
            omitted.estimated_bytes,
        ],
        |sum, s| add_totals(sum, [s.candidates, s.protected, s.estimated_bytes]),
    )
}

pub fn decode_scan_result(
    value: &Value,
    request: &ScanRequest,
) -> Result<ScanResult, &'static str> {
    let result = decode(value, MAX_RESULT_BYTES)?;
    valid_scan_result(&result, request)
        .then_some(result)
        .ok_or(ERROR_INVALID_REQUEST)
}

/// A Docker scan has exactly one scope, and the result restates that scope's
/// state and reason: a switch pause (`skipped`) and failed Docker discovery
/// (`unavailable`) must not be confused.
fn docker_agrees(result: &ScanResult) -> bool {
    matches!(result.scopes.as_slice(), [scope]
        if scope.state == result.state && scope.reason == result.reason)
}

/// Enforce the structural bounds before constructing the daemon's reply.
pub fn valid_scan_result(result: &ScanResult, request: &ScanRequest) -> bool {
    let observed = |s: &&ScopeObservation| s.state == ObservationState::Observed;
    let any_observed = result.scopes.iter().any(|s| observed(&s));
    valid_scopes(&result.scopes, &result.omitted_scopes)
        && detail(result.reason.as_deref())
        && (request.kind != SweepKind::Docker || docker_agrees(result))
        && result
            .scopes
            .iter()
            .all(|s| s.kind == request.kind && s.state != ObservationState::Unscanned)
        && match result.state {
            ObservationState::Observed => {
                result.observed_at_ms.is_some() && (any_observed || result.omitted_scopes.count > 0)
            }
            ObservationState::Empty => {
                request.kind != SweepKind::Docker
                    && result.scopes.is_empty()
                    && result.observed_at_ms.is_none()
                    && result.repositories == 0
            }
            ObservationState::Skipped | ObservationState::Unavailable => {
                !any_observed
                    && result.observed_at_ms.is_none()
                    && result.reason.is_some()
                    && result.omitted_scopes.candidates == 0
                    && result.repositories == 0
            }
            ObservationState::Unscanned => false,
        }
        && totals(
            result.scopes.iter().filter(observed),
            &result.omitted_scopes,
        ) == Some([result.candidates, result.protected, result.estimated_bytes])
        && valid_scan_entries(result)
}

/// Detailed scan members belong to an observed scope of the result, are
/// well formed and are ordered like inventory entries.
fn valid_scan_entries(result: &ScanResult) -> bool {
    result.entries.len() <= MAX_INVENTORY_ENTRIES as usize
        && result.entries.iter().all(|entry| {
            result.scopes.iter().any(|s| {
                s.state == ObservationState::Observed
                    && s.kind == entry.kind
                    && s.scope_id == entry.scope_id
            }) && valid_entry(entry)
        })
        && result
            .entries
            .windows(2)
            .all(|p| entry_key(&p[0]) <= entry_key(&p[1]))
}

pub fn decode_inventory(payload: &Value) -> Result<InventoryRequest, &'static str> {
    let request: InventoryRequest = if payload.is_null() {
        InventoryRequest::default()
    } else {
        decode(payload, MAX_REQUEST_BYTES)?
    };
    request
        .is_valid()
        .then_some(request)
        .ok_or(ERROR_INVALID_REQUEST)
}

/// One member's own fields: a protection reason exactly when DISCOVERED,
/// bounded text, and well-formed owners and container fields.
fn valid_entry(entry: &InventoryEntry) -> bool {
    let state = match entry.state {
        GcState::Discovered => entry.protection_reason.is_some(),
        GcState::Eligible => entry.protection_reason.is_none(),
        _ => false,
    };
    state
        && bounded(&entry.masked_path, MAX_DISPLAY_BYTES)
        && bounded(&entry.resource_type, MAX_DETAIL_BYTES)
        && bounded(&entry.catalogue_class, MAX_DETAIL_BYTES)
        && detail(entry.protection_reason.as_deref())
        && candidate::valid_owners(entry.kind, &entry.owners)
        && docker::valid_container_fields(
            &entry.resource_type,
            entry.origin,
            &entry.anonymous_volumes,
        )
}

fn entry_key(entry: &InventoryEntry) -> (&str, &str, &str, &str) {
    (
        entry.kind.as_str(),
        &entry.scope_id,
        &entry.masked_path,
        &entry.resource_type,
    )
}

/// `entries` lists every member of the displayed scopes up to `limit`: its
/// length is the smaller of `limit` and their candidate total. Members of
/// omitted scopes are counted in `gc.candidates.count` but never listed.
fn valid_entries(result: &InventoryResult, limit: u32) -> bool {
    let displayed = result
        .scopes
        .iter()
        .fold(0u64, |sum, s| sum.saturating_add(s.candidates));
    if result.entries.len() as u64 != displayed.min(u64::from(limit)) {
        return false;
    }
    let mut remaining: HashMap<_, _> = result
        .scopes
        .iter()
        .map(|s| {
            (
                (s.kind, s.scope_id.as_str()),
                (s.candidates - s.protected, s.protected, s.estimated_bytes),
            )
        })
        .collect();
    for entry in &result.entries {
        let Some((eligible, protected, bytes)) =
            remaining.get_mut(&(entry.kind, entry.scope_id.as_str()))
        else {
            return false;
        };
        let state = match entry.state {
            GcState::Discovered => *protected > 0,
            GcState::Eligible => *eligible > 0,
            _ => false,
        };
        if !state || !valid_entry(entry) {
            return false;
        }
        let Some(unshown_bytes) = bytes.checked_sub(entry.estimated_bytes.unwrap_or(0)) else {
            return false;
        };
        *bytes = unshown_bytes;
        if entry.state == GcState::Discovered {
            *protected -= 1;
        } else {
            *eligible -= 1;
        }
    }
    remaining
        .values()
        .all(|&(eligible, protected, bytes)| eligible != 0 || protected != 0 || bytes == 0)
        && result
            .entries
            .windows(2)
            .all(|p| entry_key(&p[0]) <= entry_key(&p[1]))
}

pub fn decode_inventory_result(
    value: &Value,
    request: &InventoryRequest,
) -> Result<InventoryResult, &'static str> {
    let result = decode(value, MAX_RESULT_BYTES)?;
    valid_inventory_result(&result, request)
        .then_some(result)
        .ok_or(ERROR_INVALID_REQUEST)
}

/// Enforce the structural bounds before constructing the daemon's reply.
pub fn valid_inventory_result(result: &InventoryResult, request: &InventoryRequest) -> bool {
    request.is_valid()
        && valid_scopes(&result.scopes, &result.omitted_scopes)
        && result
            .scopes
            .iter()
            .all(|s| request.kind.is_none_or(|kind| kind == s.kind))
        && totals(result.scopes.iter(), &result.omitted_scopes)
            .is_some_and(|[count, _, _]| count == result.candidates_count)
        && valid_entries(result, request.limit())
}

#[cfg(test)]
#[path = "inventory_tests.rs"]
mod tests;
