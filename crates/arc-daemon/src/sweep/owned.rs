//! Shared daemon wiring of the ownership-proven kinds (`worktree`, `browser`,
//! `process`; owned-resources contract, wave 1). Contract-owned: lanes call
//! these helpers from their entry modules ([`super::worktree`] Lane A,
//! [`super::browser`] Lane B, [`super::process`] Lane C) and never edit them.
//!
//! - [`gate`] is the one switch decision of an owned kind: the Governor
//!   master switch and `sweeper.enabled` stop discovery (`governor off`,
//!   `sweeper off`); `sweeper.scan_only` or the kind's own switch OFF keep
//!   discovery and recording but forbid every delete or signal. It is read
//!   in the writer transaction that claims; the destructive start itself
//!   still takes `start_guard::begin` and waits on its `start_guard::Point`.
//! - [`no_scope_scan`] and [`no_scope_run`] answer a kind that has no
//!   recorded birth (no scope): an `empty` scan and a zero pass that still
//!   reports the gate, so a closed switch reads the same before and after
//!   a lane has candidates.
use super::db;
use crate::db_worker::DbClient;
use arc_ipc::sweep::{
    inventory::{ObservationState, OmittedScopes, ScanResult},
    owned, RunResult, SweepKind,
};
use arc_storage::{
    jobs::{JobError, JobResult},
    sweep_switch::{self, Gate},
};
use rusqlite::Connection;
use std::time::Instant;

/// The switch decision of one owned kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnedGate {
    /// Discovery, recording and deletion are allowed.
    Allowed,
    /// Record candidates and their estimated size only: `sweeper.scan_only`
    /// ON, or the kind's switch OFF (its reason, e.g. `sweeper.worktrees off`).
    RecordOnly(&'static str),
    /// A master switch is OFF: nothing is discovered (`governor off`,
    /// `sweeper off`).
    Closed(&'static str),
}

#[allow(dead_code)] // wave 2 lanes call `allows_scan` and `allows_deletion`
impl OwnedGate {
    pub(crate) fn allows_scan(self) -> bool {
        !matches!(self, Self::Closed(_))
    }
    pub(crate) fn allows_deletion(self) -> bool {
        self == Self::Allowed
    }
    /// The `RunResult::gate` text; `None` when deletion is allowed.
    pub(crate) fn reason(self) -> Option<&'static str> {
        match self {
            Self::Allowed => None,
            Self::RecordOnly(reason) | Self::Closed(reason) => Some(reason),
        }
    }
}

/// The gate of `kind`, read on `connection` (inside the claim transaction
/// when deciding a delete). `project` and `docker` are rejected.
pub(crate) fn gate(connection: &Connection, kind: SweepKind) -> JobResult<OwnedGate> {
    let (Some(key), Some(off)) = (owned::switch(kind), owned::switch_off_reason(kind)) else {
        return Err(JobError::InvalidRequest);
    };
    Ok(match sweep_switch::gate(connection)? {
        Gate::GovernorOff => OwnedGate::Closed("governor off"),
        Gate::SweeperOff => OwnedGate::Closed("sweeper off"),
        _ if !sweep_switch::enabled(connection, key)? => OwnedGate::RecordOnly(off),
        Gate::ScanOnly => OwnedGate::RecordOnly("scan only"),
        Gate::Allowed => OwnedGate::Allowed,
    })
}

/// `sweep.scan` of an owned kind with no scope: nothing to scan.
pub(crate) fn no_scope_scan() -> ScanResult {
    ScanResult {
        state: ObservationState::Empty,
        reason: None,
        observed_at_ms: None,
        scopes: Vec::new(),
        omitted_scopes: OmittedScopes::default(),
        repositories: 0,
        candidates: 0,
        protected: 0,
        estimated_bytes: 0,
        entries: Vec::new(),
    }
}

/// `sweep.run` of an owned kind with no scope: nothing found, the gate shown.
pub(crate) async fn no_scope_run(
    client: &DbClient,
    kind: SweepKind,
    deadline: Instant,
) -> Result<RunResult, &'static str> {
    let gate = db(client, deadline, move |c| gate(c, kind))
        .await?
        .map_err(JobError::code)?;
    Ok(RunResult {
        scan_only: matches!(gate, OwnedGate::RecordOnly(_)),
        gate: gate.reason().map(Into::into),
        ..RunResult::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::governor::{GovernorSwitchKey as Key, SetGovernorSwitchRequest};

    fn set(c: &mut Connection, key: Key, enabled: bool) {
        let revision = sweep_switch::state(c, key).unwrap().revision;
        let request = SetGovernorSwitchRequest {
            key,
            enabled,
            expected_revision: revision,
            mutation_id: format!("{revision}-{}", "a".repeat(32)),
        };
        let tx = c.transaction().unwrap();
        arc_storage::governor::set_switch(&tx, &request, 10).unwrap();
        tx.commit().unwrap();
    }

    #[test]
    fn the_kind_switch_and_scan_only_record_only_and_masters_close() {
        let dir = std::env::temp_dir().join(format!("arc-owned-gate-{}", std::process::id()));
        let mut c = arc_storage::open_and_migrate(dir.join("db")).unwrap();
        for kind in SweepKind::OWNED {
            assert_eq!(gate(&c, kind).unwrap(), OwnedGate::Allowed);
        }
        assert!(gate(&c, SweepKind::Project).is_err());
        set(&mut c, Key::SweeperWorktrees, false);
        let off = gate(&c, SweepKind::Worktree).unwrap();
        assert_eq!(off, OwnedGate::RecordOnly("sweeper.worktrees off"));
        assert!(off.allows_scan() && !off.allows_deletion());
        assert_eq!(gate(&c, SweepKind::Browser).unwrap(), OwnedGate::Allowed);
        set(&mut c, Key::SweeperScanOnly, true);
        assert_eq!(
            gate(&c, SweepKind::Process).unwrap(),
            OwnedGate::RecordOnly("scan only")
        );
        set(&mut c, Key::SweeperEnabled, false);
        let closed = gate(&c, SweepKind::Process).unwrap();
        assert_eq!(closed, OwnedGate::Closed("sweeper off"));
        assert!(!closed.allows_scan() && closed.reason() == Some("sweeper off"));
        drop(c);
        let _ = std::fs::remove_dir_all(dir);
    }
}
