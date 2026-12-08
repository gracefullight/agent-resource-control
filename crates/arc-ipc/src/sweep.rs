//! Phase 3 sweep and usage-statistics operations (protocol 1, additive).
//!
//! Contract (wave 1): operation names, the shared GC ledger vocabulary
//! (SRS 12.11), the Activity read (SRS 12.12), the run trigger and the
//! derived sweeper health. Lane-owned wire types live in [`project`]
//! (Lane A), [`docker`] (Lane B) and [`telemetry`] (Lane C).
//!
//! Negotiation: a daemon that answers [`OPERATION_CAPABILITIES`] with
//! [`SweepCapabilities::supported`] serves every operation below; an older
//! daemon answers `UNSUPPORTED_CAPABILITY`, which clients report as
//! [`ERROR_UNSUPPORTED`]. Payloads and results are bounded JSON objects.
//!
//! Headless Sweeper (additive, no new capability string): [`OPERATION_SCAN`],
//! [`OPERATION_INVENTORY`] ([`inventory`]) and [`OPERATION_METRICS`]
//! ([`metrics`]). A daemon that does not serve one answers the generic
//! `UNSUPPORTED_CAPABILITY` (clients report [`ERROR_UNSUPPORTED`]); a client
//! never falls back to [`OPERATION_RUN`].
use crate::ERROR_INVALID_REQUEST;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

pub mod birth;
pub mod cleanup_summary;
pub mod docker;
pub mod inventory;
pub mod metrics;
pub mod owned;
pub mod project;
pub mod telemetry;

pub const CAPABILITY: &str = "sweep.v1";
pub const OPERATION_CAPABILITIES: &str = "sweep.capabilities";
/// Lane A: add, remove, pause, resume and list project roots.
pub const OPERATION_ROOTS: &str = "sweep.roots";
/// One immediate pass of one sweep kind (`arcctl sweep run --now`).
pub const OPERATION_RUN: &str = "sweep.run";
/// The Activity read (`arcctl sweep history`).
pub const OPERATION_HISTORY: &str = "sweep.history";
/// Lane B: the Docker compatibility status.
pub const OPERATION_DOCKER_STATUS: &str = "sweep.docker_status";
/// Lane C: the usage-statistics status.
pub const OPERATION_TELEMETRY_STATUS: &str = "telemetry.status";
pub const OPERATIONS: [&str; 6] = [
    OPERATION_CAPABILITIES,
    OPERATION_ROOTS,
    OPERATION_RUN,
    OPERATION_HISTORY,
    OPERATION_DOCKER_STATUS,
    OPERATION_TELEMETRY_STATUS,
];
/// A request-local scan of one kind (`arcctl sweep scan` and
/// `arcctl sweep run --scan-only`): records candidates and protections,
/// never claims, deletes, resumes or changes a switch. A mutation for the
/// adapter-role rule; runs under the pass budget.
pub const OPERATION_SCAN: &str = "sweep.scan";
/// The bounded read of the latest completed observation per scope
/// (`arcctl sweep inventory`). Never starts a scan.
pub const OPERATION_INVENTORY: &str = "sweep.inventory";
/// The typed Sweeper metrics read (`arcctl sweep metrics`).
pub const OPERATION_METRICS: &str = "sweep.metrics";
pub const HEADLESS_OPERATIONS: [&str; 3] = [OPERATION_SCAN, OPERATION_INVENTORY, OPERATION_METRICS];

/// True for every operation a current daemon routes to the sweep handler,
/// including the owned-resource birth report ([`birth::OPERATION_BIRTH`]).
pub fn served(operation: &str) -> bool {
    OPERATIONS.contains(&operation)
        || HEADLESS_OPERATIONS.contains(&operation)
        || operation == birth::OPERATION_BIRTH
}
/// The daemon does not serve the sweep operations.
pub const ERROR_UNSUPPORTED: &str = "SWEEP_UNSUPPORTED";
/// The daemon could not read or write sweep state in time.
pub const ERROR_UNAVAILABLE: &str = "SWEEP_UNAVAILABLE";
/// A mutation's reply was lost after sending; read the state back.
pub const ERROR_WRITE_UNCERTAIN: &str = "SWEEP_WRITE_UNCERTAIN";
pub const MAX_REQUEST_BYTES: usize = 16 * 1024;
pub const MAX_RESULT_BYTES: usize = 512 * 1024;
pub const MAX_HISTORY_ENTRIES: u32 = 200;
pub const DEFAULT_HISTORY_ENTRIES: u32 = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepCapabilities {
    pub capability: String,
}
impl SweepCapabilities {
    pub fn supported() -> Self {
        Self {
            capability: CAPABILITY.into(),
        }
    }
}

/// The lane that owns a ledger row. Storage projection (one column per
/// vocabulary, because SQLite cannot alter an existing CHECK): `project` and
/// `docker` are `gc_operations.ledger_kind` (migration 0015); `worktree`,
/// `browser` and `process` are `ledger_kind_ext` (0016); `conversation` and
/// `cache` are `ledger_kind_gc` (0017). Readers use the one expression of
/// `arc_storage::gc_ledger::kind`. On the wire there is no projection: a
/// new kind is never mapped onto an older one, and CLI, daemon and desktop
/// ship in one release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SweepKind {
    Project,
    Docker,
    /// SRS 12.9 Worktree Janitor (`sweeper.worktrees`).
    Worktree,
    /// SRS 12.7 Agent-Owned Browser Reaper (`sweeper.browsers`).
    Browser,
    /// SRS 12.6 orphan Process Reaper (`sweeper.processes`).
    Process,
    /// SRS 12.8 Conversation GC (`sweeper.conversations`).
    Conversation,
    /// SRS 12.10 Cache / Artifact GC (`sweeper.cache`, `sweeper.shared_cache`,
    /// `sweeper.disk_pressure`).
    Cache,
}
impl SweepKind {
    pub const ALL: [Self; 7] = [
        Self::Project,
        Self::Docker,
        Self::Worktree,
        Self::Browser,
        Self::Process,
        Self::Conversation,
        Self::Cache,
    ];
    /// The ownership-proven kinds: one fixed scope each, candidates only
    /// from managed birth records (SRS 12.4).
    pub const OWNED: [Self; 5] = [
        Self::Worktree,
        Self::Browser,
        Self::Process,
        Self::Conversation,
        Self::Cache,
    ];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Docker => "docker",
            Self::Worktree => "worktree",
            Self::Browser => "browser",
            Self::Process => "process",
            Self::Conversation => "conversation",
            Self::Cache => "cache",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
    /// True for `worktree`, `browser`, `process`, `conversation` and `cache`.
    pub const fn is_owned(self) -> bool {
        !matches!(self, Self::Project | Self::Docker)
    }
}

/// SRS 12.11: DISCOVERED -> ELIGIBLE -> CLAIMED -> REVALIDATED -> DELETING
/// -> VERIFIED / FAILED, persisted for every ledger row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GcState {
    Discovered,
    Eligible,
    Claimed,
    Revalidated,
    Deleting,
    Verified,
    Failed,
}
impl GcState {
    pub const ALL: [Self; 7] = [
        Self::Discovered,
        Self::Eligible,
        Self::Claimed,
        Self::Revalidated,
        Self::Deleting,
        Self::Verified,
        Self::Failed,
    ];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Discovered => "DISCOVERED",
            Self::Eligible => "ELIGIBLE",
            Self::Claimed => "CLAIMED",
            Self::Revalidated => "REVALIDATED",
            Self::Deleting => "DELETING",
            Self::Verified => "VERIFIED",
            Self::Failed => "FAILED",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.as_str() == value)
    }
    /// A claim is held: no second pass may act on the resource.
    pub const fn in_flight(self) -> bool {
        matches!(self, Self::Claimed | Self::Revalidated | Self::Deleting)
    }
}

/// One Activity row (SRS 12.12): what was found, protected, deleted or
/// failed. Paths are masked; reclaimed bytes are measured, `estimated`
/// marks an estimated last-use time or size (SWP-020, SWP-035).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityEntry {
    pub kind: SweepKind,
    pub resource_type: String,
    pub catalogue_class: String,
    pub masked_path: String,
    pub state: GcState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity_at_ms: Option<u64>,
    pub last_activity_evidence: String,
    pub estimated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reclaimed_bytes: Option<u64>,
    pub attempt_count: u32,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SweepKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}
impl HistoryRequest {
    pub fn is_valid(&self) -> bool {
        self.limit
            .is_none_or(|limit| (1..=MAX_HISTORY_ENTRIES).contains(&limit))
    }
    pub fn limit(&self) -> u32 {
        self.limit.unwrap_or(DEFAULT_HISTORY_ENTRIES)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryResult {
    pub entries: Vec<ActivityEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRequest {
    pub kind: SweepKind,
}

/// The outcome of one pass. `scan_only` is true when the gate allowed
/// recording only; `gate` names the switch that stopped deletion, if any.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunResult {
    pub repositories: u64,
    pub candidates: u64,
    pub protected: u64,
    pub deleted: u64,
    pub failed: u64,
    pub reclaimed_bytes: u64,
    pub scan_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
}

/// The derived `sweeper` field of `hello`/`health`/`doctor`: `off` unless a
/// sweep target is active (a registered root, or an available Docker engine
/// with `sweeper.docker` ON) while the Governor and `sweeper.enabled` are
/// ON; `scan_only` while `sweeper.scan_only` is ON.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SweeperHealth {
    #[default]
    Off,
    On,
    ScanOnly,
}
impl SweeperHealth {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::ScanOnly => "scan_only",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        [Self::Off, Self::On, Self::ScanOnly]
            .into_iter()
            .find(|health| health.as_str() == value)
    }
    /// The CLI sentence: `Sweeper off.`, `Sweeper on.` or `Sweeper scan only.`
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::Off => "Sweeper off.",
            Self::On => "Sweeper on.",
            Self::ScanOnly => "Sweeper scan only.",
        }
    }
    /// Derive from the switch values and the active targets.
    pub fn derive(
        governor: bool,
        enabled: bool,
        scan_only: bool,
        project_roots: bool,
        docker: bool,
    ) -> Self {
        if !governor || !enabled || !(project_roots || docker) {
            Self::Off
        } else if scan_only {
            Self::ScanOnly
        } else {
            Self::On
        }
    }
}

/// A display path that never shows the account name or the full tree:
/// the home prefix becomes `~`, and only the last two components are kept.
pub fn mask_path(path: &str, home: Option<&str>) -> String {
    let relative = home
        .filter(|home| !home.is_empty())
        .and_then(|home| path.strip_prefix(home.trim_end_matches('/')))
        .filter(|rest| rest.is_empty() || rest.starts_with('/'));
    let (prefix, rest) = match relative {
        Some(rest) => ("~", rest),
        None => ("", path),
    };
    let parts: Vec<&str> = rest.split('/').filter(|part| !part.is_empty()).collect();
    match parts.len() {
        0 => if prefix.is_empty() { "/" } else { "~" }.into(),
        1 | 2 => format!("{prefix}/{}", parts.join("/")),
        n => format!("{prefix}/…/{}/{}", parts[n - 2], parts[n - 1]),
    }
}

fn object_tree(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.values().all(|value| match value {
            Value::Array(items) => items.iter().all(object_tree),
            value => object_tree(value),
        }),
        _ => true,
    }
}

/// Decode one bounded JSON object (request or result).
pub fn decode<T: DeserializeOwned>(value: &Value, maximum: usize) -> Result<T, &'static str> {
    if !value.is_object()
        || !object_tree(value)
        || serde_json::to_vec(value).map_or(true, |bytes| bytes.len() > maximum)
    {
        return Err(ERROR_INVALID_REQUEST);
    }
    T::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)
}

pub fn decode_history(payload: &Value) -> Result<HistoryRequest, &'static str> {
    let request: HistoryRequest = if payload.is_null() {
        HistoryRequest::default()
    } else {
        decode(payload, MAX_REQUEST_BYTES)?
    };
    request
        .is_valid()
        .then_some(request)
        .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_history_result(
    value: &Value,
    request: &HistoryRequest,
) -> Result<HistoryResult, &'static str> {
    let result: HistoryResult = decode(value, MAX_RESULT_BYTES)?;
    (result.entries.len() <= request.limit() as usize
        && result
            .entries
            .iter()
            .all(|entry| request.kind.is_none_or(|kind| kind == entry.kind)))
    .then_some(result)
    .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_run(payload: &Value) -> Result<RunRequest, &'static str> {
    decode(payload, MAX_REQUEST_BYTES)
}

pub fn decode_run_result(value: &Value) -> Result<RunResult, &'static str> {
    decode(value, MAX_RESULT_BYTES)
}

pub fn decode_empty(payload: &Value) -> Result<(), &'static str> {
    (payload.is_null() || payload.as_object().is_some_and(|map| map.is_empty()))
        .then_some(())
        .ok_or(ERROR_INVALID_REQUEST)
}

pub fn decode_capabilities(value: &Value) -> Result<SweepCapabilities, &'static str> {
    let result: SweepCapabilities = decode(value, MAX_REQUEST_BYTES)?;
    (result == SweepCapabilities::supported())
        .then_some(result)
        .ok_or(ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod tests;
