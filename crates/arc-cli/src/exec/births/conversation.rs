//! Lane A's birth recognizer: a conversation record observed by an installed
//! vendor hook (SRS 12.8, 12.4; conversation-cache contract, lane-owned).
//!
//! A claim is made only on the installed hook route (`hook-exec`), only when
//! the run carries all three observations the hook wrote: the vendor
//! (`--arc-vendor`), the session digest (`--arc-session`) and the record path
//! (`--arc-record`: the identity path `/.vol/<device>/<inode>` of the record
//! the payload's documented `transcript_path` names, written by
//! `crate::hooks::record_path`). The record must then be one existing
//! regular file (never a symlink or directory) reachable by that identity
//! alone; it is claimed `PROVEN` as `device:inode` with the identity path as
//! its canonical path. The record's file name (Claude Code names it after
//! the raw session id) is never read, sent or stored. Path and file names
//! are never evidence, and the record's contents are never read here: the
//! daemon decides its format later (`arc-daemon` `sweep/conversation`).
//!
//! Evidence labels (never a raw argument, path or session id):
//! `managed hook_exec`, `hook transcript_path`, `vendor <id>`, the launching
//! shell `session <pid> <start> <boot>` and the vendor agent process that
//! started that shell, `agent <pid> <start> <boot>` (`none` when there is no
//! such process, `unknown` when it could not be read, which the daemon
//! treats as live).
use arc_core::process_identity::ProcessIdentity;
use arc_ipc::sweep::{
    birth::{BirthClaim, BirthEvent, BirthSource, Recognizer, LEVEL_PROVEN},
    SweepKind,
};
use std::{ffi::OsString, os::unix::fs::MetadataExt};

/// `resource_objects.resource_type` of a hook-observed conversation record.
pub(super) const RECORD: &str = "conversation_record";

pub(super) struct Conversation;

pub(super) static RECOGNIZER: Conversation = Conversation;

impl Recognizer for Conversation {
    fn kind(&self) -> SweepKind {
        SweepKind::Conversation
    }
    fn interested(&self, _argv: &[OsString]) -> bool {
        false
    }
    fn interested_in(&self, event: &BirthEvent<'_>) -> bool {
        event.record_path.is_some()
    }
    fn recognize(&self, event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        let vendor = crate::exec::usage_fields::scoped()
            .and_then(|usage| usage.vendor)
            .map(|vendor| vendor.as_str());
        claim(event, vendor, launching()).into_iter().collect()
    }
}

fn label(role: &str, identity: Result<Option<ProcessIdentity>, ()>) -> String {
    match identity {
        Ok(Some(id)) => format!("{role} {} {} {}", id.pid, id.start_token, id.boot_id),
        Ok(None) => format!("{role} none"),
        Err(()) => format!("{role} unknown"),
    }
}

fn capture(pid: u32) -> Result<Option<ProcessIdentity>, ()> {
    if pid <= 1 {
        return Ok(None);
    }
    ProcessIdentity::capture(pid).map(Some).map_err(|_| ())
}

/// The launching shell (this wrapper's parent) and the agent process that
/// started it (the parent's parent), as evidence labels.
fn launching() -> [String; 2] {
    // SAFETY: getppid has no preconditions and cannot fail.
    let parent = u32::try_from(unsafe { libc::getppid() }).unwrap_or(0);
    let shell = capture(parent);
    let agent = match &shell {
        Ok(Some(id)) => arc_platform::reaper_identity::capture(id)
            .map_err(|_| ())
            .and_then(|native| capture(native.parent_pid)),
        Ok(None) => Ok(None),
        Err(()) => Err(()),
    };
    [label("session", shell), label("agent", agent)]
}

/// The macOS volfs path that addresses a file by `device:inode` alone.
fn identity_path(device: u64, inode: u64) -> String {
    format!("/.vol/{device}/{inode}")
}

fn claim(event: &BirthEvent<'_>, vendor: Option<&str>, labels: [String; 2]) -> Option<BirthClaim> {
    if event.source != BirthSource::HookExec || event.session_key.is_none() {
        return None;
    }
    let vendor = vendor?;
    let record = event.record_path?;
    let named = std::fs::symlink_metadata(record).ok()?;
    if !named.file_type().is_file() {
        return None;
    }
    // The identity path, rebuilt from the file itself, must reach it again.
    let path = identity_path(named.dev(), named.ino());
    let by_id = std::fs::symlink_metadata(&path).ok()?;
    if !by_id.file_type().is_file() || (by_id.dev(), by_id.ino()) != (named.dev(), named.ino()) {
        return None;
    }
    let file = format!("{}:{}", named.dev(), named.ino());
    let [session, agent] = labels;
    Some(BirthClaim {
        resource_type: RECORD.into(),
        resource_identity: file.clone(),
        canonical_path: Some(path),
        canonical_file_identity: Some(file),
        process: None,
        ownership_level: LEVEL_PROVEN.into(),
        evidence: vec![
            format!("managed {}", event.source.as_str()),
            "hook transcript_path".into(),
            format!("vendor {vendor}"),
            session,
            agent,
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::jobs::JobId;
    use std::path::Path;

    fn claimed(
        source: BirthSource,
        session: Option<&str>,
        record: &Path,
        vendor: Option<&str>,
    ) -> Option<BirthClaim> {
        let job = JobId::try_from("a".repeat(32)).unwrap();
        let event = BirthEvent {
            source,
            argv: &[],
            cwd: None,
            exit_code: Some(0),
            process: None,
            uid: 0,
            executable: None,
            job_id: &job,
            session_key: session,
            lease_id: None,
            record_path: Some(record),
        };
        claim(&event, vendor, ["session none".into(), "agent none".into()])
    }

    #[test]
    fn only_a_hook_run_with_vendor_session_and_a_regular_file_is_claimed() {
        let dir = std::env::temp_dir().join(format!("arc-conv-birth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let session = "3acb5359-ba96-4012-935e-ec726553d47c";
        let file = dir.join(format!("{session}.jsonl"));
        std::fs::write(&file, b"{}\n").unwrap();
        let link = dir.join("link.jsonl");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let key = "b".repeat(64);
        let hook = BirthSource::HookExec;
        let m = std::fs::metadata(&file).unwrap();
        let identity = format!("/.vol/{}/{}", m.dev(), m.ino());
        // Claimed by identity from the documented path or the hook's
        // identity path alike; the file name (the raw session id) is never
        // part of the claim.
        for named in [file.clone(), identity.clone().into()] {
            let claim = claimed(hook, Some(&key), &named, Some("claude-code")).unwrap();
            assert_eq!(claim.canonical_path.as_deref(), Some(identity.as_str()));
            assert_eq!(claim.resource_identity, format!("{}:{}", m.dev(), m.ino()));
            assert!(!format!("{claim:?}").contains(session), "{claim:?}");
        }
        let claim = claimed(hook, Some(&key), &file, Some("claude-code")).unwrap();
        assert_eq!(claim.ownership_level, LEVEL_PROVEN);
        assert!(claim.evidence.contains(&"vendor claude-code".to_owned()));
        assert!(claim.evidence.contains(&"hook transcript_path".to_owned()));
        assert!(
            claim.evidence.iter().all(|e| !e.contains('/')),
            "no path in evidence"
        );
        // No vendor, no session, another route, a symlink or a directory: nothing.
        assert!(claimed(hook, Some(&key), &file, None).is_none());
        assert!(claimed(hook, None, &file, Some("codex")).is_none());
        assert!(claimed(BirthSource::Exec, Some(&key), &file, Some("codex")).is_none());
        assert!(claimed(hook, Some(&key), &link, Some("codex")).is_none());
        assert!(claimed(hook, Some(&key), &dir, Some("codex")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
