use super::{
    git::{parse_list, parse_status},
    pass::{protection, Inputs, MIN_AGE_MS},
    remove::verdict,
    tick, Tick, FIRST_PASS_DELAY_MS, PERIOD_MS,
};
use arc_ipc::sweep::{owned as reasons, GcState, SweepKind};
use arc_storage::gc_ledger::{LedgerRow, RecoveryVerdict};
use std::{os::unix::fs::MetadataExt, path::PathBuf, sync::atomic::AtomicU64};

#[test]
fn the_porcelain_list_marks_the_main_locked_and_prunable_records() {
    let bytes = b"worktree /r\0HEAD 1\0branch refs/heads/main\0\0worktree /w a\0HEAD 2\0detached\0locked\0\0worktree /p\0HEAD 3\0prunable gitdir file points to non-existent location\0\0worktree /l\0locked reason text\0\0";
    let entries = parse_list(bytes);
    let summary: Vec<_> = entries
        .iter()
        .map(|e| (e.path.clone(), e.main, e.locked, e.prunable))
        .collect();
    assert_eq!(
        summary,
        [
            (PathBuf::from("/r"), true, false, false),
            (PathBuf::from("/w a"), false, true, false),
            (PathBuf::from("/p"), false, false, true),
            (PathBuf::from("/l"), false, true, false),
        ]
    );
    assert!(parse_list(b"").is_empty());
}

#[test]
fn status_counts_split_untracked_from_uncommitted_and_skip_rename_sources() {
    let bytes = b" M a\0?? b\0?? c d\0R  new\0old\0A  e\0";
    assert_eq!(parse_status(bytes), (3, 2));
    assert_eq!(parse_status(b""), (0, 0));
}

fn eligible() -> Inputs {
    Inputs {
        owned: true,
        same_identity: true,
        newest_ms: Some(1_000),
        now_ms: 1_000 + MIN_AGE_MS,
        ..Inputs::default()
    }
}

#[test]
fn every_failed_condition_names_its_protection_and_the_main_worktree_comes_first() {
    assert_eq!(protection(&eligible()), None);
    type Change = fn(&mut Inputs);
    let cases: [(Change, &str); 10] = [
        (|i| i.main = true, reasons::PROTECTION_MAIN_WORKTREE),
        (
            |i| i.owned = false,
            reasons::PROTECTION_OWNERSHIP_UNVERIFIED,
        ),
        (
            |i| i.same_identity = false,
            reasons::PROTECTION_PATH_CHANGED,
        ),
        (|i| i.locked = true, reasons::PROTECTION_LOCKED),
        (
            |i| i.owner_active = true,
            reasons::PROTECTION_OWNER_SESSION_ACTIVE,
        ),
        (|i| i.other_leases = 1, reasons::PROTECTION_SHARED_LEASE),
        (|i| i.cwd = true, reasons::PROTECTION_ACTIVE_PROCESS),
        (|i| i.open = true, reasons::PROTECTION_OPEN_FILE),
        (|i| i.now_ms -= 1, reasons::PROTECTION_TOO_RECENT),
        (|i| i.newest_ms = None, reasons::PROTECTION_TOO_RECENT),
    ];
    for (change, reason) in cases {
        let mut inputs = eligible();
        change(&mut inputs);
        assert_eq!(protection(&inputs), Some(reason), "{inputs:?}");
    }
    // A main worktree is protected even when every other condition holds,
    // and whatever its age.
    let mut main = eligible();
    main.main = true;
    main.now_ms = u64::MAX;
    assert_eq!(protection(&main), Some(reasons::PROTECTION_MAIN_WORKTREE));
    // A future mtime never makes a Worktree old.
    let mut future = eligible();
    future.newest_ms = Some(future.now_ms + 1);
    assert_eq!(protection(&future), Some(reasons::PROTECTION_TOO_RECENT));
}

#[test]
fn the_first_tick_only_recovers_and_a_pass_follows_after_the_delay_then_daily() {
    let next = AtomicU64::new(u64::MAX);
    assert_eq!(tick(&next, false, 5), Tick::Idle);
    assert_eq!(tick(&next, true, 100), Tick::Recover);
    let due = 100 + FIRST_PASS_DELAY_MS;
    assert_eq!(tick(&next, false, due - 1), Tick::Idle);
    assert_eq!(tick(&next, false, due), Tick::Pass);
    assert_eq!(tick(&next, false, due + PERIOD_MS - 1), Tick::Idle);
    assert_eq!(tick(&next, false, due + PERIOD_MS), Tick::Pass);
}

fn row(path: &str, identity: &str) -> LedgerRow {
    LedgerRow {
        id: "g".into(),
        kind: SweepKind::Worktree,
        resource_type: "git_worktree".into(),
        resource_identity: format!("{identity}@{path}"),
        canonical_path: Some(path.into()),
        canonical_file_identity: Some(identity.into()),
        state: GcState::Deleting,
        attempt_count: 0,
        next_attempt_at_ms: None,
        catalogue_class: String::new(),
        masked_path: "~/w".into(),
        last_activity_at_ms: None,
        last_activity_evidence: String::new(),
        estimated: false,
        estimated_bytes: Some(4096),
        reclaimed_bytes: None,
        protection_reason: None,
        error_code: None,
        updated_at_ms: 0,
    }
}

#[test]
fn the_restart_verdict_resumes_the_same_object_and_never_touches_another() {
    let root = std::fs::canonicalize(std::env::temp_dir())
        .unwrap()
        .join(format!("arc-worktree-verdict-{}", std::process::id()));
    let wt = root.join("wt");
    std::fs::create_dir_all(&wt).unwrap();
    let meta = std::fs::metadata(&wt).unwrap();
    let identity = format!("{}:{}", meta.dev(), meta.ino());
    let path = wt.to_str().unwrap();
    assert_eq!(verdict(&row(path, &identity)), RecoveryVerdict::Resume);
    assert!(matches!(
        verdict(&row(path, "not-an-identity")),
        RecoveryVerdict::Failed(_)
    ));
    // Replaced by another directory: another inode.
    std::fs::rename(&wt, root.join("moved")).unwrap();
    std::fs::create_dir(&wt).unwrap();
    assert_eq!(
        verdict(&row(path, &identity)),
        RecoveryVerdict::IdentityChanged
    );
    // Replaced by a symlink to the original: never followed.
    std::fs::remove_dir(&wt).unwrap();
    std::os::unix::fs::symlink(root.join("moved"), &wt).unwrap();
    assert_eq!(
        verdict(&row(path, &identity)),
        RecoveryVerdict::IdentityChanged
    );
    std::fs::remove_file(&wt).unwrap();
    assert_eq!(
        verdict(&row(path, &identity)),
        RecoveryVerdict::Deleted {
            reclaimed_bytes: 4096
        }
    );
    std::fs::remove_dir_all(&root).unwrap();
}
