//! `sweep.scan` and `sweep.inventory` (headless-Sweeper contract; the
//! headless lane implements both).
//!
//! Frozen behavior:
//! - A scan is request-local ([`Mode::Scan`]): it takes the kind's pass lock,
//!   honors `Gate::allows_scan` (Governor or `sweeper.enabled` OFF: the
//!   scope is `skipped`) and reuses the current discovery, compatibility
//!   check and ledger writes. It records DISCOVERED -> protected or ELIGIBLE
//!   only: it never claims, revalidates, deletes, prunes, resumes or fails an
//!   interrupted delete, writes no `gc.delete.*` row, and never changes a
//!   switch (`sweeper.scan_only` included). Each observed scope is published
//!   atomically (`arc_storage::gc_ledger::observation`).
//! - An inventory read never walks a root, starts Docker or scans: it reads
//!   the latest observation per current scope under the normal response
//!   timeout, with the bounds of `arc_ipc::sweep::inventory`.
use super::db;
use crate::db_worker::DbClient;
use arc_ipc::sweep::{
    docker::{CandidateOrigin, MAX_ANONYMOUS_VOLUMES, RESOURCE_CONTAINER},
    inventory::{
        candidate::{self, CandidateOwner},
        InventoryEntry, InventoryRequest, InventoryResult, ObservationState, OmittedScopes,
        ScanRequest, ScanResult, ScopeObservation, DOCKER_SCOPE, MAX_INVENTORY_ENTRIES, MAX_SCOPES,
    },
    SweepKind, MAX_RESULT_BYTES,
};
use arc_storage::{
    container_artifacts,
    gc_ledger::observation::{self, Member, Stored},
    jobs::{JobError, JobResult},
    project_roots::{self, RootState},
};
use std::{collections::HashSet, time::Instant};

/// How a pass treats the candidates it discovers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The scheduled pass and `sweep.run`: recovery, claims and deletion
    /// under the gate.
    Sweep,
    /// `sweep.scan`: discovery and recording only.
    Scan,
}

/// How one scope's discovery ended in a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Attempt {
    /// A completed discovery published the scope's observation.
    Observed { repositories: u64 },
    /// Not scanned: a paused root or a closed switch.
    Skipped(&'static str),
    /// Attempted and could not complete.
    Unavailable(&'static str),
}

/// The reason of a paused root; it is a registration state, not an attempt.
pub(crate) const PAUSED: &str = "paused";

/// One scope of a scan with its masked label.
pub(crate) struct Scoped {
    pub(crate) scope_id: String,
    pub(crate) label: String,
    pub(crate) attempt: Attempt,
}

/// `sweep.scan` for one kind.
pub(crate) async fn scan(
    client: &DbClient,
    request: ScanRequest,
    deadline: Instant,
) -> Result<ScanResult, &'static str> {
    match request.kind {
        SweepKind::Project => super::project::scan(client, deadline).await,
        SweepKind::Docker => super::docker::scan(client, deadline).await,
        SweepKind::Worktree => super::worktree::scan(client, deadline).await,
        SweepKind::Browser => super::browser::scan(client, deadline).await,
        SweepKind::Process => super::process::scan(client, deadline).await,
        SweepKind::Conversation => super::conversation::scan(client, deadline).await,
        SweepKind::Cache => super::cache::scan(client, deadline).await,
    }
}

fn figures(
    kind: SweepKind,
    scope_id: String,
    label: String,
    stored: Stored,
    state: ObservationState,
    reason: Option<String>,
) -> ScopeObservation {
    ScopeObservation {
        kind,
        scope_id,
        scope: label,
        state,
        reason,
        observed_at_ms: stored.observed_at_ms,
        candidates: stored.candidates,
        protected: stored.protected,
        estimated_bytes: stored.estimated_bytes,
    }
}

/// Record the attempts and assemble the result while the caller still holds
/// the kind's pass lock, so no other pass publishes in between. A root
/// removed (or replaced) since the scan listed it is no longer a scope: its
/// observation was discarded with the registration, so it is left out of
/// the reply and no attempt is recorded for its ID.
pub(crate) async fn finish(
    client: &DbClient,
    kind: SweepKind,
    scoped: Vec<Scoped>,
    deadline: Instant,
) -> Result<ScanResult, &'static str> {
    db(client, deadline, move |c| {
        let registered: Option<HashSet<String>> = match kind {
            SweepKind::Project => Some(
                project_roots::list(c)?
                    .into_iter()
                    .map(|root| root.id)
                    .collect(),
            ),
            SweepKind::Docker
            | SweepKind::Worktree
            | SweepKind::Browser
            | SweepKind::Process
            | SweepKind::Conversation
            | SweepKind::Cache => None,
        };
        let current = |id: &str| registered.as_ref().is_none_or(|ids| ids.contains(id));
        let mut views = Vec::with_capacity(scoped.len());
        for Scoped {
            scope_id,
            label,
            attempt,
        } in scoped.into_iter().filter(|scope| current(&scope.scope_id))
        {
            let (state, reason, repositories) = match attempt {
                Attempt::Observed { repositories } => {
                    (ObservationState::Observed, None, repositories)
                }
                Attempt::Skipped(reason) => (ObservationState::Skipped, Some(reason), 0),
                Attempt::Unavailable(reason) => (ObservationState::Unavailable, Some(reason), 0),
            };
            if let Some(reason) = reason.filter(|reason| *reason != PAUSED) {
                observation::attempt(c, kind, &scope_id, state, reason)?;
            }
            let stored = observation::stored(c, kind, &scope_id)?.unwrap_or_default();
            if state == ObservationState::Observed && stored.observed_at_ms.is_none() {
                return Err(JobError::StorageFailure);
            }
            let view = figures(kind, scope_id, label, stored, state, reason.map(Into::into));
            views.push((view, repositories));
        }
        let mut result = assemble(views);
        result.entries = merged_entries(c, &result)?;
        candidate::fit_owners(&mut result, |r| &mut r.entries);
        Ok::<_, JobError>(result)
    })
    .await?
    .map_err(JobError::code)
}

fn add(sum: &mut [u64; 3], scope: &ScopeObservation) {
    sum[0] = sum[0].saturating_add(scope.candidates);
    sum[1] = sum[1].saturating_add(scope.protected);
    sum[2] = sum[2].saturating_add(scope.estimated_bytes);
}

/// The scan result: totals sum only the scopes this request observed.
fn assemble(mut views: Vec<(ScopeObservation, u64)>) -> ScanResult {
    views.sort_by(|a, b| a.0.scope_id.cmp(&b.0.scope_id));
    let observed = |scope: &ScopeObservation| scope.state == ObservationState::Observed;
    let (mut totals, mut repositories) = ([0; 3], 0);
    for (scope, repos) in views.iter().filter(|(scope, _)| observed(scope)) {
        add(&mut totals, scope);
        repositories = repos.saturating_add(repositories);
    }
    let observed_at_ms = views
        .iter()
        .filter(|(scope, _)| observed(scope))
        .filter_map(|(scope, _)| scope.observed_at_ms)
        .max();
    let state = if views.is_empty() {
        (ObservationState::Empty, None)
    } else if observed_at_ms.is_some() {
        (ObservationState::Observed, None)
    } else {
        let failed = |state| views.iter().find(|(scope, _)| scope.state == state);
        let (scope, _) = failed(ObservationState::Unavailable)
            .or_else(|| failed(ObservationState::Skipped))
            .expect("every scope is observed, skipped or unavailable");
        (scope.state, scope.reason.clone())
    };
    let rest = views.split_off(views.len().min(MAX_SCOPES));
    let mut omitted = [0; 3];
    for (scope, _) in rest.iter().filter(|(scope, _)| observed(scope)) {
        add(&mut omitted, scope);
    }
    ScanResult {
        state: state.0,
        reason: state.1,
        observed_at_ms,
        scopes: views.into_iter().map(|(scope, _)| scope).collect(),
        omitted_scopes: OmittedScopes {
            count: rest.len() as u64,
            candidates: omitted[0],
            protected: omitted[1],
            estimated_bytes: omitted[2],
        },
        repositories,
        candidates: totals[0],
        protected: totals[1],
        estimated_bytes: totals[2],
        // Filled by `finish` with the merged candidates (SWP-024).
        entries: Vec::new(),
    }
}

/// One inventory entry of a published member with its listed owners.
fn entry(
    kind: SweepKind,
    scope_id: String,
    m: Member,
    owners: Vec<CandidateOwner>,
) -> InventoryEntry {
    InventoryEntry {
        kind,
        scope_id,
        resource_type: m.resource_type,
        catalogue_class: m.catalogue_class,
        masked_path: m.masked_path,
        state: m.state,
        protection_reason: m.protection_reason,
        last_activity_at_ms: m.last_activity_at_ms,
        estimated: m.estimated,
        estimated_bytes: m.estimated_bytes,
        owners,
        // `read_inventory` fills the container fields (SWP-025).
        origin: None,
        anonymous_volumes: Vec::new(),
    }
}

/// The owners a member of `kind` lists: an owned kind's birth leases.
fn owners_of(
    c: &rusqlite::Connection,
    kind: SweepKind,
    m: &Member,
) -> JobResult<Vec<CandidateOwner>> {
    if kind.is_owned() {
        super::leases::listed_owners(c, &m.ledger_id)
    } else {
        Ok(Vec::new())
    }
}

/// A scan's detailed members (SWP-024): every merged candidate (two or more
/// owner sessions) of the scopes it observed, in inventory entry order.
fn merged_entries(c: &rusqlite::Connection, result: &ScanResult) -> JobResult<Vec<InventoryEntry>> {
    let observed: HashSet<_> = result
        .scopes
        .iter()
        .filter(|s| s.kind.is_owned() && s.state == ObservationState::Observed)
        .map(|s| (s.kind, s.scope_id.clone()))
        .collect();
    if observed.is_empty() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for (kind, scope_id, m) in observation::members(c, &observed, usize::MAX)? {
        let owners = owners_of(c, kind, &m)?;
        if super::leases::merged(&owners) && entries.len() < MAX_INVENTORY_ENTRIES as usize {
            entries.push(entry(kind, scope_id, m, owners));
        }
    }
    Ok(entries)
}

/// A current scope as the inventory reports it: a paused root is skipped, an
/// unfinished newer attempt is reported with the retained figures, and a
/// scope never observed is unscanned.
fn current(
    kind: SweepKind,
    scope_id: String,
    label: String,
    stored: Option<Stored>,
    paused: bool,
) -> ScopeObservation {
    let stored = stored.unwrap_or_default();
    let (state, reason) = match (&stored.attempt, stored.observed_at_ms) {
        _ if paused => (ObservationState::Skipped, Some(PAUSED.to_owned())),
        (Some((state, reason)), _) => (*state, Some(reason.clone())),
        (None, Some(_)) => (ObservationState::Observed, None),
        (None, None) => (ObservationState::Unscanned, None),
    };
    figures(kind, scope_id, label, stored, state, reason)
}

fn read_inventory(
    c: &rusqlite::Connection,
    request: &InventoryRequest,
    home: Option<&str>,
) -> JobResult<InventoryResult> {
    let wanted = |kind| request.kind.is_none_or(|wanted| wanted == kind);
    let mut scopes = Vec::new();
    if wanted(SweepKind::Docker) {
        let stored = observation::stored(c, SweepKind::Docker, DOCKER_SCOPE)?;
        let label = DOCKER_SCOPE.to_owned();
        scopes.push(current(
            SweepKind::Docker,
            DOCKER_SCOPE.into(),
            label,
            stored,
            false,
        ));
    }
    for kind in SweepKind::OWNED.into_iter().filter(|kind| wanted(*kind)) {
        if owned_scope(c, kind)? {
            let id = arc_ipc::sweep::owned::scope_id(kind).unwrap_or_default();
            let stored = observation::stored(c, kind, id)?;
            scopes.push(current(kind, id.into(), id.into(), stored, false));
        }
    }
    if wanted(SweepKind::Project) {
        let mut roots = project_roots::list(c)?;
        roots.sort_by(|a, b| a.id.cmp(&b.id));
        for root in roots {
            let stored = observation::stored(c, SweepKind::Project, &root.id)?;
            let label = super::project::label(&root.canonical_path, home);
            let paused = root.state == RootState::Paused;
            scopes.push(current(SweepKind::Project, root.id, label, stored, paused));
        }
    }
    // The wire order is (kind, scope ID); owned kinds sort around `project`.
    scopes.sort_by(|a, b| (a.kind.as_str(), &a.scope_id).cmp(&(b.kind.as_str(), &b.scope_id)));
    let rest = scopes.split_off(scopes.len().min(MAX_SCOPES));
    let mut omitted = [0; 3];
    rest.iter().for_each(|scope| add(&mut omitted, scope));
    let candidates_count = scopes.iter().fold(omitted[0], |sum, scope| {
        sum.saturating_add(scope.candidates)
    });
    let displayed: HashSet<_> = scopes
        .iter()
        .map(|scope| (scope.kind, scope.scope_id.clone()))
        .collect();
    let mut entries = Vec::new();
    for (kind, scope_id, m) in observation::members(c, &displayed, request.limit() as usize)? {
        let owners = owners_of(c, kind, &m)?;
        let volumes = container_fields(c, kind, &m)?;
        let mut listed = entry(kind, scope_id, m, owners);
        if let Some(volumes) = volumes {
            listed.origin = Some(CandidateOrigin::ArcCreated);
            listed.anonymous_volumes = volumes;
        }
        entries.push(listed);
    }
    let mut result = InventoryResult {
        candidates_count,
        scopes,
        omitted_scopes: OmittedScopes {
            count: rest.len() as u64,
            candidates: omitted[0],
            protected: omitted[1],
            estimated_bytes: omitted[2],
        },
        entries,
    };
    candidate::fit_owners(&mut result, |r| &mut r.entries);
    fit_volumes(&mut result);
    Ok(result)
}

/// The recorded anonymous volumes of an ARC-created container (SWP-025), or
/// `None` for every other member: only an ATTESTED container artifact lists
/// an origin.
fn container_fields(
    c: &rusqlite::Connection,
    kind: SweepKind,
    m: &Member,
) -> JobResult<Option<Vec<String>>> {
    if kind != SweepKind::Docker || m.resource_type != RESOURCE_CONTAINER {
        return Ok(None);
    }
    container_artifacts::inventory_fields(c, &m.ledger_id)
}

/// Lists fewer anonymous volumes per entry when the reply would otherwise
/// exceed `MAX_RESULT_BYTES`; the origin marker always stays.
fn fit_volumes(result: &mut InventoryResult) {
    let fits =
        |r: &InventoryResult| serde_json::to_vec(r).is_ok_and(|b| b.len() <= MAX_RESULT_BYTES);
    let mut cap = MAX_ANONYMOUS_VOLUMES;
    while cap > 0 && !fits(result) {
        cap /= 2;
        for listed in &mut result.entries {
            listed.anonymous_volumes.truncate(cap);
        }
    }
}

/// Whether an owned kind's one scope exists (its lane decides).
fn owned_scope(c: &rusqlite::Connection, kind: SweepKind) -> JobResult<bool> {
    match kind {
        SweepKind::Worktree => super::worktree::has_scope(c),
        SweepKind::Browser => super::browser::has_scope(c),
        SweepKind::Process => super::process::has_scope(c),
        SweepKind::Conversation => super::conversation::has_scope(c),
        SweepKind::Cache => super::cache::has_scope(c),
        SweepKind::Project | SweepKind::Docker => Ok(false),
    }
}

/// `sweep.inventory`: the latest observation of each current scope. One
/// writer read; no pass lock, walk or Docker call.
pub(crate) async fn inventory(
    client: &DbClient,
    request: InventoryRequest,
    deadline: Instant,
) -> Result<InventoryResult, &'static str> {
    let home = super::project::home();
    db(client, deadline, move |c| {
        read_inventory(c, &request, home.as_deref())
    })
    .await?
    .map_err(JobError::code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(id: &str, state: ObservationState, candidates: u64) -> (ScopeObservation, u64) {
        let reason = matches!(
            state,
            ObservationState::Skipped | ObservationState::Unavailable
        )
        .then(|| "governor off".to_owned());
        let observed_at_ms = (candidates > 0 || state == ObservationState::Observed).then_some(7);
        let view = ScopeObservation {
            kind: SweepKind::Project,
            scope_id: id.into(),
            scope: "~/w".into(),
            state,
            reason,
            observed_at_ms,
            candidates,
            protected: 0,
            estimated_bytes: 0,
        };
        (view, 1)
    }

    /// Totals and repositories sum only newly observed scopes; scopes beyond
    /// the cap are summarized; with none observed the first unavailable (else
    /// skipped) reason is the result's.
    #[test]
    fn scan_totals_count_only_new_observations_and_cap_the_scopes() {
        let request = ScanRequest {
            kind: SweepKind::Project,
        };
        let mut views = vec![scope(&"b".repeat(32), ObservationState::Skipped, 4)];
        for n in 0..MAX_SCOPES {
            views.push(scope(&format!("{n:032x}"), ObservationState::Observed, 1));
        }
        let result = assemble(views);
        assert_eq!(result.scopes.len(), MAX_SCOPES);
        assert_eq!(result.omitted_scopes.count, 1);
        assert_eq!(result.omitted_scopes.candidates, 0);
        assert_eq!((result.candidates, result.repositories), (128, 128));
        assert!(arc_ipc::sweep::inventory::valid_scan_result(
            &result, &request
        ));

        let result = assemble(vec![
            scope(&"a".repeat(32), ObservationState::Skipped, 2),
            scope(&"c".repeat(32), ObservationState::Unavailable, 0),
        ]);
        assert_eq!(result.state, ObservationState::Unavailable);
        assert_eq!((result.candidates, result.repositories), (0, 0));
        assert!(arc_ipc::sweep::inventory::valid_scan_result(
            &result, &request
        ));
        assert_eq!(assemble(Vec::new()).state, ObservationState::Empty);
    }
}
