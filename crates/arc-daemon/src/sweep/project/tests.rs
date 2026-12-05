//! Lane A unit tests: the inactivity decision table, the catalogue, the
//! walk's repository/inventory split, canonical identity states and the
//! project verifier's verdicts. Filesystem fixtures are temporary
//! directories removed on drop; no daemon, no network, no host state.
use super::{
    catalogue::{self, Class},
    identity::{GroupIdentity, Node, NodeState},
    inactivity::{self, Inputs},
    recover, scan,
};
use arc_ipc::sweep::{project::*, GcState, SweepKind};
use arc_storage::gc_ledger::{LedgerRow, RecoveryVerdict};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

static SEQ: AtomicU64 = AtomicU64::new(0);

/// A temporary fixture directory, removed on drop on every exit path.
struct TempDir(PathBuf);
impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "arc-project-{}-{label}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
    fn path(&self) -> &Path {
        &self.0
    }
    fn join(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn node(path: &Path) -> Node {
    let metadata = fs::symlink_metadata(path).unwrap();
    use std::os::unix::fs::MetadataExt;
    Node {
        path: path.to_str().unwrap().to_owned(),
        device: metadata.dev(),
        inode: metadata.ino(),
    }
}

fn inputs() -> Inputs {
    Inputs {
        now_ms: 100 * inactivity::DAY_MS,
        days: 30,
        newest_mtime_ms: 10 * inactivity::DAY_MS,
        complete: true,
        git_activity_ms: None,
        identity_intact: true,
        same_filesystem: true,
        active_process: false,
        open_file: false,
    }
}

#[test]
fn every_inactivity_condition_names_its_protection_reason_and_order() {
    assert_eq!(inactivity::protection(&inputs()), None);
    let mut base = inputs();
    base.same_filesystem = false;
    base.identity_intact = false;
    base.active_process = true;
    assert_eq!(
        inactivity::protection(&base),
        Some(PROTECTION_OTHER_FILESYSTEM),
        "the filesystem check comes first"
    );
    let mut base = inputs();
    base.identity_intact = false;
    base.complete = false;
    base.active_process = true;
    assert_eq!(inactivity::protection(&base), Some(PROTECTION_PATH_CHANGED));
    let mut base = inputs();
    base.complete = false;
    base.active_process = true;
    assert_eq!(
        inactivity::protection(&base),
        Some(PROTECTION_SCAN_INCOMPLETE)
    );
    let mut base = inputs();
    base.active_process = true;
    base.open_file = true;
    assert_eq!(
        inactivity::protection(&base),
        Some(PROTECTION_ACTIVE_PROCESS)
    );
    let mut base = inputs();
    base.open_file = true;
    assert_eq!(inactivity::protection(&base), Some(PROTECTION_OPEN_FILE));
    // Recent Git activity only protects when the tree changed after it.
    let mut base = inputs();
    base.git_activity_ms = Some(95 * inactivity::DAY_MS);
    base.newest_mtime_ms = 96 * inactivity::DAY_MS;
    assert_eq!(
        inactivity::protection(&base),
        Some(PROTECTION_RECENT_GIT_ACTIVITY)
    );
    base.newest_mtime_ms = 94 * inactivity::DAY_MS;
    assert_eq!(
        inactivity::protection(&base),
        Some(PROTECTION_RECENTLY_MODIFIED)
    );
    base.newest_mtime_ms = 69 * inactivity::DAY_MS;
    assert_eq!(inactivity::protection(&base), None);
    // The tree must be older than the cutoff.
    let mut base = inputs();
    base.newest_mtime_ms = 69 * inactivity::DAY_MS;
    assert_eq!(inactivity::protection(&base), None);
    base.newest_mtime_ms = 70 * inactivity::DAY_MS;
    assert_eq!(
        inactivity::protection(&base),
        Some(PROTECTION_RECENTLY_MODIFIED)
    );
    base.newest_mtime_ms = 71 * inactivity::DAY_MS;
    assert_eq!(
        inactivity::protection(&base),
        Some(PROTECTION_RECENTLY_MODIFIED)
    );
}

#[test]
fn the_catalogue_matches_only_its_versioned_names_and_contexts() {
    let none: Vec<String> = Vec::new();
    for name in catalogue::BUILD_OUTPUTS {
        assert_eq!(
            catalogue::classify(name, &none),
            Some(Class::BuildOutput),
            "{name}"
        );
    }
    for name in catalogue::DEPENDENCIES {
        assert_eq!(
            catalogue::classify(name, &none),
            Some(Class::Dependency),
            "{name}"
        );
    }
    assert_eq!(
        catalogue::classify("cmake-build-release", &none),
        Some(Class::BuildOutput)
    );
    assert_eq!(catalogue::classify("cmake-build-", &none), None);
    let dotnet = vec!["App.csproj".to_owned()];
    assert_eq!(
        catalogue::classify("bin", &dotnet),
        Some(Class::BuildOutput)
    );
    assert_eq!(
        catalogue::classify("obj", &dotnet),
        Some(Class::BuildOutput)
    );
    assert_eq!(catalogue::classify("bin", &none), None);
    let go = vec!["go.sum".to_owned()];
    assert_eq!(catalogue::classify("vendor", &go), Some(Class::Dependency));
    assert_eq!(catalogue::classify("vendor", &none), None);
    for outside in [".env", "src", "local.db", "scratch", "notes", ".git"] {
        assert_eq!(catalogue::classify(outside, &none), None, "{outside}");
    }
    // Project data is never deleted wherever it appears (SWP-031).
    for data in [
        ".git",
        ".env",
        ".env.local",
        "local.db",
        "dev.SQLite",
        "app.sqlite3",
        "store.db3",
        "warehouse.duckdb",
        "app.db-wal",
        "app.sqlite-shm",
        "app.sqlite3-journal",
    ] {
        assert!(catalogue::protected_name(data.as_bytes()), "{data}");
    }
    for output in [
        ".db",
        "lib.rlib",
        "main.o",
        "envelope",
        "db",
        "dbg.js",
        "app.db.js",
    ] {
        assert!(!catalogue::protected_name(output.as_bytes()), "{output}");
    }
    assert_eq!(Class::BuildOutput.days(), BUILD_OUTPUT_DAYS);
    assert_eq!(Class::Dependency.days(), DEPENDENCY_DAYS);
}

#[test]
fn the_walk_counts_repositories_separately_and_keeps_non_git_folders_inventory_only() {
    let dir = TempDir::new("walk");
    let root = dir.path();
    for repo in ["app", "app/nested", "worktree"] {
        fs::create_dir_all(dir.join(repo).join(".git")).unwrap();
    }
    fs::create_dir_all(dir.join("app/target")).unwrap();
    fs::create_dir_all(dir.join("app/nested/build")).unwrap();
    fs::create_dir_all(dir.join("notes/target")).unwrap();
    fs::create_dir_all(dir.join("plain")).unwrap();
    // A symlinked directory is never entered and never catalogued.
    std::os::unix::fs::symlink(dir.join("app/target"), dir.join("link")).unwrap();
    let device = fs::symlink_metadata(root).unwrap();
    use std::os::unix::fs::MetadataExt;
    let walk = scan::walk(
        root,
        device.dev(),
        Instant::now() + std::time::Duration::from_secs(5),
    );
    assert!(walk.complete);
    let mut paths: Vec<String> = walk
        .repositories
        .iter()
        .map(|repo| {
            repo.path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    paths.sort();
    assert_eq!(paths, ["app", "app/nested", "worktree"]);
    let app = walk
        .repositories
        .iter()
        .find(|repo| repo.path == dir.join("app"))
        .unwrap();
    assert_eq!(app.found.len(), 1);
    assert_eq!(app.found[0].name, "target");
    assert_eq!(app.found[0].class, Class::BuildOutput);
    let mut inventory: Vec<String> = walk
        .inventory
        .iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    inventory.sort();
    assert_eq!(
        inventory,
        ["notes", "plain"],
        "a folder holding a repository is not inventory"
    );
}

#[test]
fn a_node_identity_is_same_gone_or_changed_and_a_symlink_is_never_same() {
    let dir = TempDir::new("identity");
    let target = dir.join("target");
    fs::create_dir_all(&target).unwrap();
    let recorded = node(&target);
    assert_eq!(recorded.state(), NodeState::Same);
    // Gone: removed while the parent chain is unchanged.
    fs::remove_dir(&target).unwrap();
    assert_eq!(recorded.state(), NodeState::Gone);
    // Changed: a new directory at the same path has a new inode.
    fs::create_dir_all(&target).unwrap();
    assert_eq!(recorded.state(), NodeState::Changed);
    // Changed: a symlink swapped in for the directory.
    let recorded = node(&target);
    let elsewhere = dir.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::rename(&target, dir.join("moved")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &target).unwrap();
    assert_eq!(recorded.state(), NodeState::Changed);
    // A parent replaced by a symlink also changes the identity.
    let inner = dir.join("parent/child");
    fs::create_dir_all(&inner).unwrap();
    let recorded = node(&inner);
    fs::rename(dir.join("parent"), dir.join("parent-real")).unwrap();
    std::os::unix::fs::symlink(dir.join("parent-real"), dir.join("parent")).unwrap();
    assert_eq!(recorded.state(), NodeState::Changed);
}

#[test]
fn a_group_identity_round_trips_and_is_intact_only_when_every_member_is() {
    let dir = TempDir::new("group");
    let root = dir.path();
    let member = dir.join("target");
    fs::create_dir_all(&member).unwrap();
    let identity = GroupIdentity {
        version: super::identity::VERSION,
        root: node(root),
        repository: root.to_str().unwrap().to_owned(),
        members: vec![node(&member)],
    };
    let decoded = GroupIdentity::decode(&identity.encode()).unwrap();
    assert_eq!(decoded, identity);
    assert!(identity.intact());
    assert!(GroupIdentity::decode("not json").is_none());
    let mut wrong_version = identity.clone();
    wrong_version.version += 1;
    assert!(GroupIdentity::decode(&wrong_version.encode()).is_none());
    let mut empty = identity.clone();
    empty.members.clear();
    assert!(GroupIdentity::decode(&empty.encode()).is_none());
    fs::remove_dir(&member).unwrap();
    assert!(!identity.intact());
}

fn row(identity: Option<String>) -> LedgerRow {
    LedgerRow {
        id: "row-1".into(),
        kind: SweepKind::Project,
        resource_type: "project_build_output".into(),
        resource_identity: "/fixture/target".into(),
        canonical_path: Some("/fixture/target".into()),
        canonical_file_identity: identity,
        state: GcState::Deleting,
        attempt_count: 1,
        next_attempt_at_ms: None,
        catalogue_class: "build_output".into(),
        masked_path: "~/target".into(),
        last_activity_at_ms: None,
        last_activity_evidence: "fixture".into(),
        estimated: false,
        estimated_bytes: None,
        reclaimed_bytes: None,
        protection_reason: None,
        error_code: None,
        updated_at_ms: 0,
    }
}

#[test]
fn the_project_verifier_refuses_a_changed_identity_and_resumes_an_unchanged_one() {
    let dir = TempDir::new("verdict");
    let root = dir.path();
    let member = dir.join("target");
    fs::create_dir_all(&member).unwrap();
    let identity = GroupIdentity {
        version: super::identity::VERSION,
        root: node(root),
        repository: root.to_str().unwrap().to_owned(),
        members: vec![node(&member)],
    };
    assert_eq!(
        recover::verdict(&row(Some(identity.encode()))),
        RecoveryVerdict::Resume
    );
    // A symlink swapped in for the member: never deleted.
    let elsewhere = dir.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::rename(&member, dir.join("moved")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &member).unwrap();
    assert_eq!(
        recover::verdict(&row(Some(identity.encode()))),
        RecoveryVerdict::IdentityChanged
    );
    // A member removed before the restart: deleted, with no claimed bytes.
    fs::remove_file(&member).unwrap();
    fs::remove_dir(dir.join("moved")).unwrap();
    let gone = GroupIdentity {
        members: vec![node(&elsewhere)],
        ..identity.clone()
    };
    fs::remove_dir(&elsewhere).unwrap();
    assert_eq!(
        recover::verdict(&row(Some(gone.encode()))),
        RecoveryVerdict::Deleted { reclaimed_bytes: 0 }
    );
    // An unreadable or absent identity is never deleted.
    assert_eq!(
        recover::verdict(&row(None)),
        RecoveryVerdict::IdentityChanged
    );
    assert_eq!(
        recover::verdict(&row(Some("{}".into()))),
        RecoveryVerdict::IdentityChanged
    );
    // A row that appeared after the verdicts were read is not deleted.
    let verdicts = recover::verdicts(&[row(Some(identity.encode()))]);
    let mut unknown = row(Some(identity.encode()));
    unknown.id = "row-2".into();
    assert_eq!(
        arc_storage::gc_ledger::DeletingVerifier::verify(&verdicts, &unknown),
        RecoveryVerdict::Failed("NOT_VERIFIED".into())
    );
    assert_eq!(
        arc_storage::gc_ledger::DeletingVerifier::kind(&verdicts),
        SweepKind::Project
    );
}

#[test]
fn the_registration_notice_names_the_scope_the_catalogue_and_permanent_removal() {
    let notice = registration_notice("/fixture/work", false);
    for phrase in [
        "Registering /fixture/work for Project Sweep.",
        "30 days",
        "90 days",
        "currently OFF",
        ".env",
        "Permanent removal",
        "arcctl sweep roots pause|remove",
    ] {
        assert!(notice.contains(phrase), "{phrase}: {notice}");
    }
    assert!(registration_notice("/fixture/work", true).contains("currently ON"));
}
