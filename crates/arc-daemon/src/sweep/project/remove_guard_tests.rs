//! Staging location, interrupted setup, inherited descriptors and the
//! single decision snapshot.
use super::super::{sys::BoundDir, vault, vault::Staged, Hooks};
use super::{
    age_dir, candidate, child_watchdog, entries, inert, instrumentation, node, races::staged_path,
    remove_at_barrier, stale_file, with_hooks, GroupIdentity, Removal, TempDir, ANY_MTIME, VERSION,
};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{ChildStdin, Command, Stdio},
    sync::mpsc,
};

/// Removes a renamed fixture tree on every exit path.
struct Moved(PathBuf);
impl Drop for Moved {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_staging_location_that_moves_with_the_root_is_never_used() {
    let dir = TempDir::new("common-parent");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"original").unwrap();
    let parent = dir.0.parent().unwrap().to_path_buf();
    // The only offered location shares a renameable parent with the root.
    vault::TEST_ANCHOR.with(|anchor| *anchor.borrow_mut() = Some(parent.clone()));
    assert!(!vault::fixed_relative_to(&dir.0, &parent));
    assert!(vault::fixed_relative_to(&dir.0, &dir.1));
    let moved = Moved(PathBuf::from(format!("{}-moved", parent.display())));
    let mut reached = false;
    let removal = with_hooks(
        &identity,
        ANY_MTIME,
        Hooks {
            before_start: &mut inert,
            barrier: &mut inert,
            before_detach: &mut inert,
            before_purge: &mut inert,
            after_listing: &mut || {},
            after_checks: &mut || {
                // After the last location check, move the common parent.
                reached = true;
                fs::rename(&parent, &moved.0)
            },
        },
    );
    assert_eq!(
        removal,
        Removal::Failed {
            code: "STAGING_UNAVAILABLE",
            reclaimed: 0
        }
    );
    assert!(!reached);
    let tree = if parent.exists() { &parent } else { &moved.0 };
    assert_eq!(
        fs::read(tree.join("registered/target/artifact.o")).unwrap(),
        b"original"
    );
    assert_eq!(entries(&parent), ["registered"]);
}

#[test]
fn operating_system_temp_is_never_used_for_new_payloads() {
    let dir = TempDir::new("temp-anchor");
    let root = dir.1.join("registered");
    let member = root.join("target");
    fs::create_dir_all(&member).unwrap();
    fs::write(member.join("artifact.o"), b"original").unwrap();
    let identity = GroupIdentity {
        version: VERSION,
        root: node(&root),
        repository: root.to_str().unwrap().into(),
        members: vec![node(&member)],
    };
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let anchor = temp
        .join(dir.1.file_name().unwrap())
        .with_extension("vault");
    assert!(vault::fixed_relative_to(&root, &anchor));
    vault::TEST_ANCHOR.with(|configured| *configured.borrow_mut() = Some(anchor.clone()));
    let result = remove_at_barrier(&identity, &mut || panic!("must stay at source"));
    assert_eq!(
        result,
        Removal::Failed {
            code: "STAGING_UNAVAILABLE",
            reclaimed: 0
        }
    );
    assert!(!anchor.exists());
    assert_eq!(fs::read(member.join("artifact.o")).unwrap(), b"original");
    dir.stage_here();
}

#[test]
fn the_payload_stays_put_when_the_roots_parent_moves_after_the_last_check() {
    let dir = TempDir::new("fixed-anchor");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"payload").unwrap();
    fs::write(dir.0.join("keep.txt"), b"source").unwrap();
    let parent = dir.0.parent().unwrap().to_path_buf();
    let moved = Moved(PathBuf::from(format!("{}-moved", parent.display())));
    let stage = staged_path(&dir, &identity);
    let mut reached = false;
    let removal = with_hooks(
        &identity,
        ANY_MTIME,
        Hooks {
            before_start: &mut inert,
            barrier: &mut inert,
            before_detach: &mut inert,
            before_purge: &mut inert,
            after_listing: &mut || {},
            after_checks: &mut || {
                reached = true;
                fs::rename(&parent, &moved.0)?;
                // The payload did not travel with the project tree.
                assert!(!stage.starts_with(&moved.0));
                assert_eq!(fs::read(stage.join("payload/artifact.o"))?, b"payload");
                Ok(())
            },
        },
    );
    assert!(reached);
    assert!(matches!(removal, Removal::Removed(_)), "{removal:?}");
    assert!(!stage.exists());
    assert_eq!(entries(&moved.0.join("registered")), ["keep.txt"]);
    assert_eq!(
        fs::read(moved.0.join("registered/keep.txt")).unwrap(),
        b"source"
    );
}

#[test]
fn a_vault_left_after_directory_creation_is_reconciled() {
    let dir = TempDir::new("empty-vault");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"stale").unwrap();
    let stage = staged_path(&dir, &identity);
    fs::DirBuilder::new().mode(0o700).create(&stage).unwrap();
    let removal = remove_at_barrier(&identity, &mut inert);
    assert!(matches!(removal, Removal::Removed(_)), "{removal:?}");
    assert!(!member.exists());
    assert!(!stage.exists());
}

#[test]
fn a_vault_left_after_manifest_creation_is_reconciled() {
    let dir = TempDir::new("manifest-vault");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"stale").unwrap();
    let root = BoundDir::open(&dir.0).unwrap();
    let stage = Staged::create(
        &root,
        BoundDir::open(&dir.0).unwrap(),
        c"target".into(),
        &identity.members[0],
    )
    .unwrap_or_else(|_| panic!("create stage"));
    // Interrupted after the manifest: no rename, no cleanup.
    stage.interrupt();
    let path = staged_path(&dir, &identity);
    assert_eq!(entries(&path), ["restore.json"]);
    let removal = remove_at_barrier(&identity, &mut inert);
    assert!(matches!(removal, Removal::Removed(_)), "{removal:?}");
    assert!(!member.exists());
    assert!(!path.exists());
}

#[test]
fn a_vault_with_unexpected_content_is_kept_with_the_member() {
    let dir = TempDir::new("foreign-vault");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"stale").unwrap();
    let stage = staged_path(&dir, &identity);
    fs::DirBuilder::new().mode(0o700).create(&stage).unwrap();
    fs::write(stage.join("notes"), b"keep").unwrap();
    fs::set_permissions(stage.join("notes"), fs::Permissions::from_mode(0o600)).unwrap();
    let removal = remove_at_barrier(&identity, &mut inert);
    assert_eq!(
        removal,
        Removal::Failed {
            code: "STAGED_ENTRY_KEPT",
            reclaimed: 0
        }
    );
    assert_eq!(fs::read(stage.join("notes")).unwrap(), b"keep");
    assert_eq!(fs::read(member.join("artifact.o")).unwrap(), b"stale");
}

#[test]
fn malformed_and_mismatched_restore_records_are_preserved() {
    let dir = TempDir::new("unmatched-record");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"original").unwrap();
    let root = BoundDir::open(&dir.0).unwrap();
    let stage = Staged::create(
        &root,
        BoundDir::open(&dir.0).unwrap(),
        c"target".into(),
        &identity.members[0],
    )
    .unwrap_or_else(|_| panic!("create stage"));
    stage.interrupt();
    let record = staged_path(&dir, &identity).join("restore.json");
    let valid = fs::read(&record).unwrap();
    let mut wrong_parent = serde_json::from_slice::<serde_json::Value>(&valid).unwrap();
    wrong_parent["parent_inode"] = serde_json::json!(identity.root.inode + 1);
    let mut wrong_member = serde_json::from_slice::<serde_json::Value>(&valid).unwrap();
    wrong_member["original"]["inode"] = serde_json::json!(identity.members[0].inode + 1);
    for content in [
        b"unrelated text".to_vec(),
        serde_json::to_vec(&wrong_parent).unwrap(),
        serde_json::to_vec(&wrong_member).unwrap(),
    ] {
        fs::write(&record, &content).unwrap();
        assert_eq!(
            remove_at_barrier(&identity, &mut || panic!(
                "invalid record must block staging"
            )),
            Removal::Failed {
                code: "STAGED_ENTRY_KEPT",
                reclaimed: 0
            }
        );
        assert_eq!(fs::read(&record).unwrap(), content);
        assert_eq!(fs::read(member.join("artifact.o")).unwrap(), b"original");
    }
}

/// Holds the file open for writing. On request it starts a child that
/// inherits the descriptor, closes its own copy and reports the child.
const HOLDER: &str = r#"exec 3>>"$1"
echo ready
read go
sleep 600 </dev/null >/dev/null 2>&1 &
exec 3>&-
echo handed
read done
"#;

struct Holder {
    _shell: child_watchdog::Owned,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
}

impl Holder {
    fn spawn(file: &Path) -> Self {
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("HOME", file.parent().unwrap())
            .env("PATH", "/bin:/usr/bin")
            .args(["-c", HOLDER, "holder"])
            .arg(file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        instrumentation::forward(&mut command);
        let (send, lines) = mpsc::channel();
        let mut shell = child_watchdog::Owned::spawn(&mut command).unwrap();
        let stdout = shell.child.stdout.take().unwrap();
        let stdin = shell.child.stdin.take();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let holder = Self {
            _shell: shell,
            stdin,
            lines,
        };
        assert_eq!(holder.line(), "ready");
        holder
    }

    fn line(&self) -> String {
        self.lines
            .recv_timeout(child_watchdog::WATCHDOG)
            .expect("holder reply within the watchdog")
    }

    /// Returns once the child holds the only copy of the descriptor.
    fn hand_to_child(&mut self) {
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(b"go\n").unwrap();
        stdin.flush().unwrap();
        assert_eq!(self.line(), "handed");
    }
}

#[test]
fn a_descriptor_inherited_after_the_process_listing_protects_the_staged_file() {
    let dir = TempDir::new("inherited");
    let (identity, member) = candidate(&dir);
    let file = member.join("artifact.o");
    fs::write(&file, b"before").unwrap();
    let mut holder = Holder::spawn(&file);
    let mut handed = false;
    let removal = with_hooks(
        &identity,
        ANY_MTIME,
        Hooks {
            before_start: &mut inert,
            barrier: &mut inert,
            before_detach: &mut inert,
            before_purge: &mut inert,
            after_listing: &mut || {
                // The listed holder forks an unlisted child and closes its
                // copy before it is inspected.
                holder.hand_to_child();
                handed = true;
            },
            after_checks: &mut inert,
        },
    );
    assert!(handed);
    assert_eq!(
        removal,
        Removal::Failed {
            code: "STAGED_IN_USE",
            reclaimed: 0
        }
    );
    assert_eq!(fs::read(&file).unwrap(), b"before");
    assert!(!staged_path(&dir, &identity).exists());
    drop(holder);
}

#[test]
fn a_backdated_file_added_after_the_decision_snapshot_is_kept() {
    let dir = TempDir::new("decision-snapshot");
    let (identity, member) = candidate(&dir);
    let nested = member.join("nested");
    fs::create_dir(&nested).unwrap();
    let newest = stale_file(&nested.join("a.o"), b"a");
    age_dir(&nested);
    age_dir(&member);
    let nested_mtime = fs::metadata(&nested).unwrap().modified().unwrap();
    let incoming = nested.join("incoming.o");
    let mut inserted = false;
    let removal = with_hooks(
        &identity,
        newest,
        Hooks {
            before_start: &mut inert,
            barrier: &mut || {
                // A timestamp-preserving sync after the decision snapshot.
                inserted = true;
                fs::write(&incoming, b"synced")?;
                fs::File::options()
                    .write(true)
                    .open(&incoming)?
                    .set_modified(nested_mtime)?;
                fs::File::open(&nested)?.set_modified(nested_mtime)
            },
            before_detach: &mut inert,
            before_purge: &mut inert,
            after_listing: &mut || {},
            after_checks: &mut inert,
        },
    );
    assert!(inserted);
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(
        fs::metadata(&nested).unwrap().modified().unwrap(),
        nested_mtime
    );
    assert_eq!(fs::read(&incoming).unwrap(), b"synced");
    assert_eq!(fs::read(nested.join("a.o")).unwrap(), b"a");
}

#[test]
fn the_inactivity_decision_reads_the_captured_snapshot() {
    use crate::sweep::project::{
        catalogue::Class,
        inactivity::{self, ProcessActivity},
    };
    use arc_ipc::sweep::project::PROTECTION_RECENTLY_MODIFIED;
    let dir = TempDir::new("decision-source");
    let (identity, member) = candidate(&dir);
    let nested = member.join("nested");
    fs::create_dir(&nested).unwrap();
    let old = stale_file(&nested.join("a.o"), b"a");
    age_dir(&nested);
    age_dir(&member);
    let activity = ProcessActivity::capture();
    let now = crate::db_worker::jobs::now();
    let decide = |prepared: &super::super::Prepared| {
        inactivity::decide(
            Class::BuildOutput,
            &identity,
            &activity,
            now,
            None,
            prepared.tree_facts(),
        )
    };
    let stale = super::super::Prepared::capture(identity.clone(), super::deadline()).unwrap();
    assert_eq!(stale.tree_facts().newest_mtime_ms, old);
    assert_eq!(decide(&stale), None);
    // A recent entry deep in the tree is part of the one captured walk.
    fs::write(nested.join("fresh.o"), b"new").unwrap();
    let fresh = super::super::Prepared::capture(identity.clone(), super::deadline()).unwrap();
    assert!(fresh.tree_facts().newest_mtime_ms > old);
    assert_eq!(decide(&fresh), Some(PROTECTION_RECENTLY_MODIFIED));
}
