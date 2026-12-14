//! Lane C's birth recognizer: launch-descendant attribution (SRS 12.4,
//! 12.6; owned-resources contract, lane-owned).
//!
//! Only the Managed Launcher route (`arcctl launch`: a declared vendor and a
//! session key, no hook event or hook overhead) is observed. The agent was
//! spawned as the leader of its own process group by the managed-exec spawn
//! (`process_group(0)`), so when it has exited, every live process of this
//! user that is still in that group, started after the agent and runs under
//! the same real and effective UID is a descendant that outlived the
//! session. Each one is claimed PROVEN: the managed birth (the job and its
//! wrapper) joined to the OS identity (PID, start time, boot), the UID and
//! the executable's path and file identity. Names and paths are never
//! evidence; a process that left the group is not claimed.
use arc_ipc::sweep::{
    birth::{BirthClaim, BirthEvent, BirthSource, Recognizer, LEVEL_ATTESTED, LEVEL_PROVEN},
    SweepKind,
};
use std::ffi::OsString;

/// `resource_objects.resource_type` of a launch descendant; the daemon's
/// `sweep::process` reads the same value.
pub(crate) const RESOURCE_TYPE: &str = "launch_process";
/// At most this many descendants are claimed for one launch.
const MAX_CLAIMS: usize = 32;

pub(super) struct Process;

pub(super) static RECOGNIZER: Process = Process;

/// The Managed Launcher route of this run, from its scoped usage fields.
fn launch_route() -> bool {
    let hook_event = crate::exec::event_key::scoped().is_some();
    crate::exec::usage_fields::scoped().is_some_and(|usage| {
        !hook_event
            && usage.hook_overhead_ms.is_none()
            && usage.vendor.is_some()
            && usage.session_key.is_some()
    })
}

impl Recognizer for Process {
    fn kind(&self) -> SweepKind {
        SweepKind::Process
    }
    fn interested(&self, _argv: &[OsString]) -> bool {
        launch_route()
    }
    /// The Launcher runs the agent as the leader of its own group, so the
    /// agent's own birth exists at spawn. It is claimed while the agent runs;
    /// no descendant can have outlived a session that is still going.
    fn started(&self, event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        if event.source != BirthSource::Launch || event.exit_code.is_some() {
            return Vec::new();
        }
        event
            .process
            .and_then(|agent| claim(agent, agent.pid, event.uid, LEVEL_ATTESTED))
            .into_iter()
            .collect()
    }
    fn recognize(&self, event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        if event.source != BirthSource::Launch {
            return Vec::new();
        }
        let Some(agent) = event.process else {
            return Vec::new();
        };
        if event.exit_code.is_none() {
            return self.started(event);
        }
        let Ok(agent_start) = agent.start_token.parse::<u64>() else {
            return Vec::new();
        };
        let scan = arc_platform::process_scan::scan();
        let members = scan.processes.into_iter().filter(|p| {
            p.process_group == agent.pid
                && p.identity.pid != agent.pid
                && p.identity.boot_id == agent.boot_id
                && p.start_us().is_some_and(|start| start >= agent_start)
        });
        members
            .filter_map(|p| claim(&p.identity, agent.pid, event.uid, LEVEL_PROVEN))
            .take(MAX_CLAIMS)
            .collect()
    }
}

/// The claim of one live group member, read fresh from the OS. A descendant
/// is PROVEN because the job's own group contains it; the agent itself is
/// ATTESTED, joined to the job the Launcher registered and its OS identity.
fn claim(
    process: &arc_ipc::jobs::ProcessIdentity,
    group: u32,
    uid: u32,
    level: &str,
) -> Option<BirthClaim> {
    let native = arc_platform::reaper_identity::capture(process).ok()?;
    if native.real_uid != uid || native.effective_uid != uid {
        return None;
    }
    Some(BirthClaim {
        resource_type: RESOURCE_TYPE.into(),
        resource_identity: identity_key(process),
        canonical_path: Some(native.executable.to_str()?.to_owned()),
        canonical_file_identity: Some(format!(
            "{}:{}",
            native.executable_device, native.executable_inode
        )),
        process: Some(process.clone()),
        ownership_level: level.into(),
        evidence: vec!["launch_process_group".into(), format!("group:{group}")],
    })
}

/// `pid:start_token:boot_id`, the unique identity of one process.
fn identity_key(process: &arc_ipc::jobs::ProcessIdentity) -> String {
    format!(
        "{}:{}:{}",
        process.pid, process.start_token, process.boot_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::jobs::{JobId, ProcessIdentity};
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };

    fn event<'a>(
        source: BirthSource,
        process: Option<&'a ProcessIdentity>,
        job: &'a JobId,
    ) -> BirthEvent<'a> {
        exited(source, process, job, Some(0))
    }

    fn exited<'a>(
        source: BirthSource,
        process: Option<&'a ProcessIdentity>,
        job: &'a JobId,
        exit_code: Option<i32>,
    ) -> BirthEvent<'a> {
        BirthEvent {
            source,
            argv: &[],
            cwd: None,
            exit_code,
            process,
            uid: unsafe { libc::getuid() },
            executable: None,
            job_id: job,
            session_key: None,
            lease_id: None,
            record_path: None,
        }
    }

    #[test]
    fn only_the_launch_route_is_observed() {
        assert!(!RECOGNIZER.interested(&["git".into()]));
        let job = JobId::try_from("a".repeat(32)).unwrap();
        let me = ProcessIdentity::capture(std::process::id()).unwrap();
        assert!(RECOGNIZER
            .recognize(&event(BirthSource::Exec, Some(&me), &job))
            .is_empty());
        assert!(RECOGNIZER
            .recognize(&event(BirthSource::Launch, None, &job))
            .is_empty());
    }

    /// While the agent runs, its own birth is claimed ATTESTED from the live
    /// group leader; the exit scan claims only what outlived it.
    #[test]
    fn the_running_agent_is_claimed_attested_and_the_exit_scan_skips_it() {
        let mut agent = Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let identity = ProcessIdentity::capture(agent.id()).unwrap();
        let job = JobId::try_from("c".repeat(32)).unwrap();
        let running = exited(BirthSource::Launch, Some(&identity), &job, None);
        let started = RECOGNIZER.started(&running);
        let claimed = RECOGNIZER.recognize(&running);
        let after = RECOGNIZER.recognize(&event(BirthSource::Launch, Some(&identity), &job));
        let _ = (agent.kill(), agent.wait());
        assert_eq!(started.len(), 1, "{started:?}");
        assert_eq!(started[0].process.as_ref(), Some(&identity));
        assert_eq!(started[0].ownership_level, LEVEL_ATTESTED);
        assert_eq!(started, claimed);
        // The agent is gone now, so the exit scan claims no survivor of its group.
        assert!(after.iter().all(|c| c.process.as_ref() != Some(&identity)));
        // The start claim is never made on another route.
        assert!(RECOGNIZER
            .started(&event(BirthSource::Exec, Some(&identity), &job))
            .is_empty());
    }

    /// A live member of the exited leader's group is claimed PROVEN with its
    /// fresh identity; the leader itself and other groups are not.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_surviving_group_member_is_claimed_with_its_identity() {
        let mut leader = Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let group = leader.id();
        let mut member = Command::new("/bin/sleep")
            .arg("30")
            .process_group(group as i32)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let leader_identity = ProcessIdentity::capture(group).unwrap();
        let member_identity = ProcessIdentity::capture(member.id()).unwrap();
        let job = JobId::try_from("b".repeat(32)).unwrap();
        let claims =
            RECOGNIZER.recognize(&event(BirthSource::Launch, Some(&leader_identity), &job));
        let _ = (member.kill(), leader.kill(), member.wait(), leader.wait());
        assert_eq!(claims.len(), 1, "{claims:?}");
        let claim = &claims[0];
        assert_eq!(claim.process.as_ref(), Some(&member_identity));
        assert_eq!(claim.resource_identity, identity_key(&member_identity));
        assert_eq!(claim.ownership_level, LEVEL_PROVEN);
        assert_eq!(claim.resource_type, RESOURCE_TYPE);
        assert!(claim.evidence.contains(&format!("group:{group}")));
        assert!(claim
            .canonical_path
            .as_deref()
            .is_some_and(|p| p.starts_with('/')));
    }
}
