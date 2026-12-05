//! Current filesystem, registration and policy checks before project deletion.
use super::{
    catalogue::Class,
    destroy::Outcome,
    identity::{GroupIdentity, Node, NodeState},
    inactivity::{self, ProcessActivity},
    pipeline::{blocking, gate_name},
    remove::{self, Prepared},
    scan,
};
use crate::db_worker::DbClient;
use arc_ipc::{governor::GovernorSwitchKey as Key, sweep::project::PROTECTION_PATH_CHANGED};
use arc_storage::{jobs::JobResult, project_roots, sweep_switch};
use rusqlite::Connection;
use std::time::Instant;

pub(super) fn stop_reason(
    connection: &Connection,
    root: &Node,
    registration: Option<&str>,
    class: Class,
) -> JobResult<Option<&'static str>> {
    if !project_roots::authorizes(
        connection,
        &root.path,
        root.device,
        root.inode,
        registration,
    )? {
        return Ok(Some("root removed or paused"));
    }
    let (key, reason) = match class {
        Class::BuildOutput => (Key::SweeperBuildArtifacts, "build output switch off"),
        Class::Dependency => (Key::SweeperDependencyDirs, "dependency switch off"),
    };
    Ok((!sweep_switch::enabled(connection, key)?).then_some(reason))
}

pub(super) async fn revalidate(
    identity: GroupIdentity,
    class: Class,
    deadline: Instant,
    background: bool,
) -> Result<Result<Prepared, &'static str>, &'static str> {
    blocking(background, move || {
        if !identity.intact() {
            return Err(PROTECTION_PATH_CHANGED);
        }
        if !scan::still_eligible(&identity, class, deadline) {
            return Err("catalogue or Git ignore changed");
        }
        let activity = ProcessActivity::capture();
        let git_activity = scan::git_activity(std::path::Path::new(&identity.repository), deadline);
        // One descriptor-relative walk is both the inactivity evidence and
        // the baseline every later read is verified against, so no entry
        // can join the approved tree between the decision and the capture.
        let prepared = Prepared::capture(identity.clone(), deadline)?;
        match inactivity::decide(
            class,
            &identity,
            &activity,
            crate::db_worker::jobs::now(),
            git_activity,
            prepared.tree_facts(),
        ) {
            Some(reason) => Err(reason),
            None => Ok(prepared),
        }
    })
    .await
}

pub(super) async fn resume(
    client: &DbClient,
    mut identity: GroupIdentity,
    class: Class,
    deadline: Instant,
    background: bool,
) -> Result<Outcome, &'static str> {
    identity
        .members
        .retain(|member| member.state() != NodeState::Gone);
    let root = identity.root.clone();
    let prepared = match revalidate(identity, class, deadline, background).await? {
        Ok(prepared) => prepared,
        Err(reason) => return Ok(Outcome::Protected(reason)),
    };
    let stopped = super::db_job(client, deadline, background, move |connection| {
        crate::sweep::start_guard::load(connection);
        Ok(gate_name(sweep_switch::gate(connection)?)
            .or(stop_reason(connection, &root, None, class)?))
    })
    .await?;
    if let Some(reason) = stopped {
        return Ok(Outcome::Protected(reason));
    }
    blocking(background, move || {
        Outcome::Removal(remove::remove(prepared))
    })
    .await
}
