//! Fresh native observations of a recorded launch descendant (SRS 12.6).
//! Nothing is cached between passes; an unreadable observation is reported
//! as such and never becomes eligibility.
//!
//! The four identity fields are the PID, the start time (with the boot),
//! the real and effective UID, and the executable (path and file identity).
//! A signal is sent only after all four were read again and matched the
//! birth record, immediately before the `kill` call. A group signal is sent
//! only to the recorded group, while a verified member still holds it (a
//! process group ID is not reused while the group has a member).
use arc_core::process_identity::{probe_live, IdentityStatus, ProcessIdentity};
use arc_platform::{process_scan, reaper_identity};
use std::{os::unix::fs::MetadataExt, time::UNIX_EPOCH};

/// What a recorded process is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Identity {
    /// All four fields match the record.
    Matches,
    /// No live process holds the recorded PID and start time.
    Gone,
    /// The PID now names another process, or the executable or UID differs.
    Changed,
    /// Unreadable now; nothing is decided.
    Indeterminate,
}

/// The recorded facts a process is checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recorded {
    pub process: ProcessIdentity,
    pub uid: u32,
    pub executable: Option<String>,
    pub file_identity: Option<String>,
}

/// Read the four identity fields again and compare them with the record.
pub(crate) fn identity(recorded: &Recorded) -> Identity {
    // SAFETY: getuid and geteuid have no preconditions and cannot fail.
    let (uid, euid) = unsafe { (libc::getuid(), libc::geteuid()) };
    match probe_live(&recorded.process) {
        IdentityStatus::VerifiedMatch => (),
        IdentityStatus::Missing => return Identity::Gone,
        IdentityStatus::Mismatch => return Identity::Changed,
        IdentityStatus::Indeterminate => return Identity::Indeterminate,
    }
    let Ok(current) = reaper_identity::capture(&recorded.process) else {
        return match probe_live(&recorded.process) {
            IdentityStatus::Missing => Identity::Gone,
            IdentityStatus::Mismatch => Identity::Changed,
            _ => Identity::Indeterminate,
        };
    };
    let file = format!("{}:{}", current.executable_device, current.executable_inode);
    let path = current.executable.to_str();
    let same = recorded.uid == uid
        && recorded.uid == euid
        && current.real_uid == recorded.uid
        && current.effective_uid == recorded.uid
        && recorded.file_identity.as_deref() == Some(file.as_str())
        && recorded.executable.as_deref() == path;
    if same {
        Identity::Matches
    } else {
        Identity::Changed
    }
}

/// The live process group of `pid`, if readable.
pub(crate) fn group_of(pid: u32) -> Option<u32> {
    // SAFETY: getpgid has no memory preconditions.
    let group = unsafe { libc::getpgid(pid as libc::pid_t) };
    u32::try_from(group).ok().filter(|group| *group > 0)
}

/// The live members of process group `group` of this user.
pub(crate) fn group_members(group: u32) -> Vec<ProcessIdentity> {
    process_scan::scan()
        .processes
        .into_iter()
        .filter(|p| p.process_group == group)
        .map(|p| p.identity)
        .collect()
}

/// Whether any process of this user is in a process group whose leader is
/// gone: the only shape a launch descendant that outlived its session can
/// have. The cadence reads the database only when one exists.
pub(crate) fn orphaned_group_exists() -> bool {
    let processes = process_scan::scan().processes;
    let live: std::collections::HashSet<u32> = processes.iter().map(|p| p.identity.pid).collect();
    processes.iter().any(|p| {
        p.process_group != p.identity.pid
            && p.process_group > 1
            && !live.contains(&p.process_group)
            && !arc_core::process_identity::process_is_alive(p.process_group)
    })
}

/// Ranking signal only (SRS 12.6 "Claude Code 버전 판정"): the executable
/// at the recorded path was replaced or rewritten after the process
/// started, so the process runs an older version. Never a reason to signal.
pub(crate) fn older_version(recorded: &Recorded) -> bool {
    let Some(path) = &recorded.executable else {
        return false;
    };
    let Ok(start_us) = recorded.process.start_token.parse::<u128>() else {
        return false;
    };
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    let replaced = recorded.file_identity.as_deref()
        != Some(format!("{}:{}", metadata.dev(), metadata.ino()).as_str());
    let rewritten = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .is_some_and(|t| t.as_micros() > start_us);
    replaced || rewritten
}

/// The resident bytes of one process (the estimated and reclaimed amount).
pub(crate) fn resident_bytes(pid: u32) -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: an exact proc_taskinfo buffer for one PID.
        let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of_val(&info) as i32;
        let written = unsafe {
            libc::proc_pidinfo(
                pid as i32,
                libc::PROC_PIDTASKINFO,
                0,
                (&mut info as *mut libc::proc_taskinfo).cast(),
                size,
            )
        };
        (written == size).then_some(info.pti_resident_size)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = pid;
        None
    }
}

/// Whether the process holds its terminal's foreground (a user terminal or
/// a dev server attached to one). Unreadable is `None`.
pub(crate) fn foreground(process: &ProcessIdentity) -> Option<bool> {
    reaper_identity::foreground(process).ok()
}

/// What one signal is addressed to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// The whole recorded group: every live member is a verified owned
    /// process of this pass.
    Group(u32),
    /// One verified process.
    Process(u32),
}

/// Send `signal`, after every recorded member of the target was verified
/// again right now (all four fields, and its group). Returns false, sending
/// nothing, when any check fails.
pub(crate) fn signal(
    target: &Target,
    members: &[Recorded],
    group: Option<u32>,
    signal: i32,
) -> bool {
    let verified = !members.is_empty()
        && members.iter().all(|m| {
            identity(m) == Identity::Matches
                && (group.is_none() || group_of(m.process.pid) == group)
        });
    if !verified {
        return false;
    }
    let pid = match target {
        Target::Group(group) => -(*group as libc::pid_t),
        Target::Process(pid) => *pid as libc::pid_t,
    };
    // SAFETY: kill has no memory preconditions; the target was verified
    // above, immediately before this call.
    unsafe { libc::kill(pid, signal) == 0 }
}

/// Whether every recorded member has ended and no live process remains in
/// the group (no owned child left behind).
pub(crate) fn ended(members: &[Recorded], group: Option<u32>) -> bool {
    let gone = members.iter().all(|m| {
        matches!(
            probe_live(&m.process),
            IdentityStatus::Missing | IdentityStatus::Mismatch
        )
    });
    gone && group.is_none_or(|group| group_members(group).is_empty())
}

/// Wait up to `budget` for [`ended`], observing every few milliseconds.
pub(crate) async fn wait_ended(
    members: &[Recorded],
    group: Option<u32>,
    budget: std::time::Duration,
) -> bool {
    let deadline = std::time::Instant::now() + budget;
    loop {
        if ended(members, group) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn recorded(pid: u32) -> Recorded {
        let process = ProcessIdentity::capture(pid).unwrap();
        let native = reaper_identity::capture(&process).unwrap();
        Recorded {
            process,
            uid: native.real_uid,
            executable: native.executable.to_str().map(str::to_owned),
            file_identity: Some(format!(
                "{}:{}",
                native.executable_device, native.executable_inode
            )),
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn identity_detects_each_changed_field_and_a_signal_needs_all_four() {
        let mut child = Command::new("/bin/sleep")
            .arg("30")
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let record = recorded(child.id());
        assert_eq!(identity(&record), Identity::Matches);
        assert!(!older_version(&record));
        let mut start = record.clone();
        start.process.start_token =
            (start.process.start_token.parse::<u64>().unwrap() - 1).to_string();
        assert_eq!(identity(&start), Identity::Changed);
        let mut file = record.clone();
        file.file_identity = Some("1:2".into());
        assert_eq!(identity(&file), Identity::Changed);
        assert!(older_version(&file), "a replaced executable ranks as older");
        let mut uid = record.clone();
        uid.uid ^= 1;
        assert_eq!(identity(&uid), Identity::Changed);
        // A changed record never reaches kill: the child is still alive.
        assert!(!signal(
            &Target::Process(child.id()),
            &[start],
            None,
            libc::SIGTERM
        ));
        assert_eq!(child.try_wait().unwrap(), None);
        assert!(resident_bytes(child.id()).is_some_and(|bytes| bytes > 0));
        assert!(signal(
            &Target::Process(child.id()),
            std::slice::from_ref(&record),
            None,
            libc::SIGKILL
        ));
        child.wait().unwrap();
        assert_eq!(identity(&record), Identity::Gone);
        assert!(ended(&[record], None));
    }
}
