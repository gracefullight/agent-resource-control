//! Shared vocabulary of the ownership-proven sweep kinds (`worktree`,
//! `browser`, `process`: owned-resources contract, wave 1; `conversation`,
//! `cache`: conversation-cache contract, wave 1).
//!
//! - One fixed scope per kind ([`scope_id`]): candidates come from managed
//!   birth records, never from a registered root. The scope is reported by
//!   `sweep.inventory` only while the lane says it exists; a scan of a kind
//!   without one is `empty` and prints [`empty_text`].
//! - One shared protection-reason list ([`REASONS`]). Lanes record exactly
//!   these strings as `protection_reason`; inventory and history print them.
//!   The existing project phrases are reused for holder and identity cases.
//! - Per-kind run-summary verbs ([`run_verb`]); the `RunResult` wire fields
//!   stay unchanged (`deleted` counts removals and terminations alike).
use super::{project, SweepKind};
use crate::governor::GovernorSwitchKey;

/// A process `cwd` is inside the resource (SRS 12.9, 12.7).
pub const PROTECTION_ACTIVE_PROCESS: &str = project::PROTECTION_ACTIVE_PROCESS;
/// A live process holds a file inside the resource open.
pub const PROTECTION_OPEN_FILE: &str = project::PROTECTION_OPEN_FILE;
/// The canonical path no longer names the recorded object (AT-SWP-09).
pub const PROTECTION_PATH_CHANGED: &str = project::PROTECTION_PATH_CHANGED;
/// The repository's main worktree; protected with every switch ON or OFF.
pub const PROTECTION_MAIN_WORKTREE: &str = "main worktree";
/// `git worktree lock` or a live browser lock.
pub const PROTECTION_LOCKED: &str = "locked";
/// Another lease references the resource (AT-SWP-13, SWP-004).
pub const PROTECTION_SHARED_LEASE: &str = "shared lease";
/// The owner session is open, or ended less than the grace ago.
pub const PROTECTION_OWNER_SESSION_ACTIVE: &str = "owner session active";
/// Younger than the kind's minimum age (Worktree: 7 days).
pub const PROTECTION_TOO_RECENT: &str = "too recent";
/// A personal Chrome, Edge or Firefox profile root (SAFE-003).
pub const PROTECTION_PERSONAL_PROFILE: &str = "personal browser profile";
/// A recorded PID's start time, UID or executable differs (AT-SWP-14).
pub const PROTECTION_IDENTITY_CHANGED: &str = "identity changed";
pub const PROTECTION_WORKTREES_OFF: &str = "sweeper.worktrees off";
pub const PROTECTION_BROWSERS_OFF: &str = "sweeper.browsers off";
pub const PROTECTION_PROCESSES_OFF: &str = "sweeper.processes off";
pub const PROTECTION_CONVERSATIONS_OFF: &str = "sweeper.conversations off";
pub const PROTECTION_CACHE_OFF: &str = "sweeper.cache off";
/// A shared dependency cache while `sweeper.shared_cache` is OFF (default).
pub const PROTECTION_SHARED_CACHE_OFF: &str = "sweeper.shared_cache off";
/// A conversation store whose vendor format version has no adapter rule
/// (SRS 12.8 'Protected/Unsupported'): inventory only.
pub const PROTECTION_UNSUPPORTED_FORMAT: &str = "unsupported format";
/// A record inside a database (SQLite, LevelDB) rather than a standalone file.
pub const PROTECTION_NOT_STANDALONE: &str = "not a standalone file";
/// A build or tool is running in the cache's directory (SRS 12.10).
pub const PROTECTION_LIVE_BUILD: &str = "live build";
/// Not on the rebuildable catalogue (SWP-015 item 3).
pub const PROTECTION_NOT_REBUILDABLE: &str = "not rebuildable";
/// INFERRED or UNKNOWN ownership: inventory only (SRS 12.4, AT-SWP-06).
pub const PROTECTION_OWNERSHIP_UNVERIFIED: &str = "ownership_unverified";

/// Every protection reason an owned kind may record.
pub const REASONS: [&str; 21] = [
    PROTECTION_ACTIVE_PROCESS,
    PROTECTION_OPEN_FILE,
    PROTECTION_PATH_CHANGED,
    PROTECTION_MAIN_WORKTREE,
    PROTECTION_LOCKED,
    PROTECTION_SHARED_LEASE,
    PROTECTION_OWNER_SESSION_ACTIVE,
    PROTECTION_TOO_RECENT,
    PROTECTION_PERSONAL_PROFILE,
    PROTECTION_IDENTITY_CHANGED,
    PROTECTION_WORKTREES_OFF,
    PROTECTION_BROWSERS_OFF,
    PROTECTION_PROCESSES_OFF,
    PROTECTION_OWNERSHIP_UNVERIFIED,
    PROTECTION_CONVERSATIONS_OFF,
    PROTECTION_CACHE_OFF,
    PROTECTION_SHARED_CACHE_OFF,
    PROTECTION_UNSUPPORTED_FORMAT,
    PROTECTION_NOT_STANDALONE,
    PROTECTION_LIVE_BUILD,
    PROTECTION_NOT_REBUILDABLE,
];

/// The `error_code` of a delete the safety validator stopped (SAFE-010):
/// the row ends FAILED and the candidate is kept.
pub const ERROR_VALIDATOR_TOOL_CRASHED: &str = "VALIDATOR_TOOL_CRASHED";
pub const ERROR_VALIDATOR_TOOL_TIMEOUT: &str = "VALIDATOR_TOOL_TIMEOUT";
/// The candidate's state could not be read (permission denied).
pub const ERROR_VALIDATOR_UNREADABLE: &str = "VALIDATOR_UNREADABLE";
/// The ledger row has no recorded identity to compare against.
pub const ERROR_VALIDATOR_IDENTITY_MISSING: &str = "VALIDATOR_IDENTITY_MISSING";
pub const VALIDATOR_ERRORS: [&str; 4] = [
    ERROR_VALIDATOR_TOOL_CRASHED,
    ERROR_VALIDATOR_TOOL_TIMEOUT,
    ERROR_VALIDATOR_UNREADABLE,
    ERROR_VALIDATOR_IDENTITY_MISSING,
];

/// The one scope of an owned kind (`worktree`, `browser`, `process`);
/// `None` for `project` and `docker`.
pub const fn scope_id(kind: SweepKind) -> Option<&'static str> {
    if kind.is_owned() {
        Some(kind.as_str())
    } else {
        None
    }
}

/// The kind's own switch (SRS 15.5, default ON); `None` for `project`
/// (registered roots) and `docker` (`sweeper.docker`, its own lane).
pub const fn switch(kind: SweepKind) -> Option<GovernorSwitchKey> {
    match kind {
        SweepKind::Worktree => Some(GovernorSwitchKey::SweeperWorktrees),
        SweepKind::Browser => Some(GovernorSwitchKey::SweeperBrowsers),
        SweepKind::Process => Some(GovernorSwitchKey::SweeperProcesses),
        SweepKind::Conversation => Some(GovernorSwitchKey::SweeperConversations),
        SweepKind::Cache => Some(GovernorSwitchKey::SweeperCache),
        SweepKind::Project | SweepKind::Docker => None,
    }
}

/// The protection reason recorded while the kind's switch is OFF.
pub const fn switch_off_reason(kind: SweepKind) -> Option<&'static str> {
    match kind {
        SweepKind::Worktree => Some(PROTECTION_WORKTREES_OFF),
        SweepKind::Browser => Some(PROTECTION_BROWSERS_OFF),
        SweepKind::Process => Some(PROTECTION_PROCESSES_OFF),
        SweepKind::Conversation => Some(PROTECTION_CONVERSATIONS_OFF),
        SweepKind::Cache => Some(PROTECTION_CACHE_OFF),
        SweepKind::Project | SweepKind::Docker => None,
    }
}

/// The first-use text of a scan with nothing to scan. Project keeps its
/// registration hint; the owned kinds name where their candidates come from.
pub const fn empty_text(kind: SweepKind) -> &'static str {
    match kind {
        SweepKind::Project => {
            "Register a Git folder first: arcctl sweep roots add <folder>, then arcctl sweep scan"
        }
        SweepKind::Docker => "No local Docker engine to scan.",
        SweepKind::Worktree => {
            "No agent-started Worktrees recorded yet. Worktrees created by agents through arcctl appear here."
        }
        SweepKind::Browser => {
            "No agent-owned browser profiles recorded yet. Profiles of browsers started by agents through arcctl appear here."
        }
        SweepKind::Process => {
            "No agent-started processes recorded yet. Processes started by agents through arcctl appear here."
        }
        SweepKind::Conversation => {
            "No agent chat histories recorded yet. Chat histories of agent sessions seen through ARC's hooks appear here."
        }
        SweepKind::Cache => {
            "No rebuildable caches recorded yet. Caches in folders where agents ran builds through arcctl appear here."
        }
    }
}

/// The run-summary verb for `RunResult::deleted`.
pub const fn run_verb(kind: SweepKind) -> &'static str {
    match kind {
        SweepKind::Project | SweepKind::Docker | SweepKind::Conversation => "deleted",
        SweepKind::Worktree | SweepKind::Browser | SweepKind::Cache => "removed",
        SweepKind::Process => "terminated",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_kinds_have_one_scope_one_switch_and_their_own_text() {
        for kind in SweepKind::ALL {
            assert_eq!(scope_id(kind).is_some(), kind.is_owned(), "{kind:?}");
            assert_eq!(switch(kind).is_some(), kind.is_owned(), "{kind:?}");
            assert_eq!(switch_off_reason(kind).is_some(), kind.is_owned());
            if let (Some(key), Some(reason)) = (switch(kind), switch_off_reason(kind)) {
                assert!(key.default_enabled(), "{kind:?} defaults ON");
                assert_eq!(reason, format!("{} off", key.as_str()));
            }
        }
        assert_eq!(scope_id(SweepKind::Worktree), Some("worktree"));
        assert!(empty_text(SweepKind::Project).starts_with("Register a Git folder"));
        for kind in SweepKind::OWNED {
            assert!(!empty_text(kind).contains("roots add"), "{kind:?}");
        }
        assert_eq!(run_verb(SweepKind::Process), "terminated");
        assert_eq!(run_verb(SweepKind::Browser), "removed");
        assert_eq!(run_verb(SweepKind::Project), "deleted");
        let mut unique = REASONS.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), REASONS.len());
        assert!(REASONS.contains(&"ownership_unverified"));
        assert!(REASONS.contains(&"active process") && REASONS.contains(&"path changed"));
    }
}
