use super::super::{sys::BoundDir, vault::Staged};
use super::{
    age_dir, candidate, check_removal, deadline, inert, node, remove_at_barrier, stale_file,
    GroupIdentity, Removal, TempDir, ANY_MTIME,
};
use crate::sweep::project::{recover, scan};
use arc_ipc::sweep::{GcState, SweepKind};
use arc_storage::gc_ledger::{LedgerRow, RecoveryVerdict};
use std::{cell::RefCell, io::Write};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) fn staged_path(dir: &TempDir, identity: &GroupIdentity) -> PathBuf {
    dir.1.join(format!(
        ".arc-sweep-removal-{:x}-{:x}-{:x}",
        identity.root.device, identity.root.inode, identity.members[0].inode
    ))
}

#[test]
fn a_root_moved_during_final_validation_gets_its_staged_member_back() {
    let dir = TempDir::new("final-root");
    let outside = TempDir::new("final-destination");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"original").unwrap();
    let moved = outside.0.join("relocated");
    let stage = staged_path(&dir, &identity);
    let mut observed = false;
    let removal = check_removal(&identity, ANY_MTIME, &mut inert, &mut inert, &mut || {
        observed = true;
        assert!(!stage.starts_with(&dir.0));
        assert!(!member.exists());
        assert_eq!(fs::read(stage.join("payload/artifact.o"))?, b"original");
        fs::rename(&dir.0, &moved)?;
        assert!(
            stage.is_dir(),
            "the root did not carry the staging directory"
        );
        Ok(())
    });
    assert!(observed);
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(
        fs::read(moved.join("target/artifact.o")).unwrap(),
        b"original"
    );
    assert!(!stage.exists());
}

#[test]
fn a_writable_descriptor_opened_at_start_protects_the_staged_file() {
    let dir = TempDir::new("late-writer");
    let (identity, member) = candidate(&dir);
    let file = member.join("artifact.o");
    fs::write(&file, b"before").unwrap();
    let modified = fs::metadata(&file).unwrap().modified().unwrap();
    let writer = RefCell::new(None::<fs::File>);
    let stage = staged_path(&dir, &identity);
    let removal = check_removal(
        &identity,
        ANY_MTIME,
        &mut || {
            *writer.borrow_mut() = Some(fs::OpenOptions::new().write(true).open(&file)?);
            Ok(())
        },
        &mut inert,
        &mut || {
            assert!(!file.exists());
            assert_eq!(fs::read(stage.join("payload/artifact.o"))?, b"before");
            let mut writer = writer.borrow_mut();
            let file = writer.as_mut().unwrap();
            file.write_all(b"edited")?;
            file.set_modified(modified)
        },
    );
    assert_eq!(
        removal,
        Removal::Failed {
            code: "STAGED_IN_USE",
            reclaimed: 0
        }
    );
    assert_eq!(fs::read(&file).unwrap(), b"edited");
    assert!(!stage.exists());
    drop(writer.into_inner());
    assert!(matches!(
        remove_at_barrier(&identity, &mut inert),
        Removal::Removed(_)
    ));
    assert!(!member.exists());
}

#[test]
fn a_backdated_entry_added_to_a_later_member_keeps_the_whole_group() {
    let dir = TempDir::new("group-edit");
    let (mut identity, first) = candidate(&dir);
    let later = dir.0.join("build");
    fs::create_dir(&later).unwrap();
    identity.members.push(node(&later));
    let a = stale_file(&first.join("artifact.o"), b"original");
    let b = stale_file(&later.join("artifact.o"), b"original");
    age_dir(&first);
    age_dir(&later);
    let incoming = later.join("incoming.o");
    let mut observed = false;
    let removal = check_removal(
        &identity,
        a.max(b),
        &mut || {
            observed = true;
            assert!(stale_file(&incoming, b"new") <= a.max(b) + 1000);
            Ok(())
        },
        &mut inert,
        &mut inert,
    );
    assert!(observed);
    assert_eq!(removal, Removal::Changed(0));
    assert_eq!(fs::read(&incoming).unwrap(), b"new");
    assert_eq!(fs::read(first.join("artifact.o")).unwrap(), b"original");
    assert_eq!(fs::read(later.join("artifact.o")).unwrap(), b"original");
}

pub(super) fn deleting_row(identity: &GroupIdentity) -> LedgerRow {
    let path = identity.members[0].path.clone();
    LedgerRow {
        id: "staged".into(),
        kind: SweepKind::Project,
        resource_type: "project_build_output".into(),
        resource_identity: path.clone(),
        canonical_path: Some(path),
        canonical_file_identity: Some(identity.encode()),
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

fn assert_quarantine_kept(dir: &TempDir, identity: &GroupIdentity, stage: &Path, expected: &[u8]) {
    assert_eq!(
        recover::verdict(&deleting_row(identity)),
        RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
    );
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(stage.join("restore.json")).unwrap()).unwrap();
    assert_eq!(record["original"]["path"], identity.members[0].path);
    assert_eq!(record["parent_inode"], identity.root.inode);
    assert_eq!(
        fs::read(stage.join("payload/artifact.o")).unwrap(),
        expected
    );
    // A subsequent scan of an enclosing registration must not treat the
    // retained payload's nested repository or its target as candidates.
    let anchor = &dir.1;
    let walk = scan::walk(anchor, identity.root.device, deadline());
    assert!(walk.complete);
    assert!(walk
        .repositories
        .iter()
        .all(|repo| !repo.path.starts_with(stage)));
    let stats = scan::tree_stats(&node(anchor), deadline());
    assert_eq!(stats.protection, Some("protected project data"));
    assert_eq!(
        fs::read(stage.join("payload/artifact.o")).unwrap(),
        expected
    );
}

#[test]
fn a_restore_collision_keeps_both_trees_through_reconciliation_and_the_next_scan() {
    let dir = TempDir::new("collision");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"original").unwrap();
    let stage = staged_path(&dir, &identity);
    let removal = check_removal(&identity, ANY_MTIME, &mut inert, &mut inert, &mut || {
        fs::create_dir_all(stage.join("payload/repo/.git"))?;
        fs::create_dir_all(stage.join("payload/repo/target"))?;
        fs::create_dir(&member)?;
        fs::write(member.join("artifact.o"), b"replacement")
    });
    assert_eq!(
        removal,
        Removal::Failed {
            code: "STAGED_ENTRY_KEPT",
            reclaimed: 0
        }
    );
    assert_quarantine_kept(&dir, &identity, &stage, b"original");
    assert_eq!(fs::read(member.join("artifact.o")).unwrap(), b"replacement");
}

#[test]
fn an_interrupted_detach_is_kept_through_reconciliation_and_the_next_scan() {
    let dir = TempDir::new("interrupted");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"original").unwrap();
    fs::create_dir_all(member.join("repo/.git")).unwrap();
    fs::create_dir_all(member.join("repo/target")).unwrap();
    let root = BoundDir::open(&dir.0).unwrap();
    let mut stage = Staged::create(
        &root,
        BoundDir::open(&dir.0).unwrap(),
        c"target".into(),
        &identity.members[0],
    )
    .unwrap_or_else(|_| panic!("create stage"));
    stage.detach().unwrap_or_else(|_| panic!("detach member"));
    // Drop all descriptors without validation, purge or restore.
    drop(stage);
    drop(root);
    assert!(!member.exists());
    assert_quarantine_kept(&dir, &identity, &staged_path(&dir, &identity), b"original");
}

#[test]
fn legacy_root_parent_vault_prevents_reporting_a_missing_member_as_deleted() {
    let dir = TempDir::new("legacy-vault");
    let (identity, member) = candidate(&dir);
    fs::write(member.join("artifact.o"), b"legacy payload").unwrap();
    let legacy = dir
        .0
        .parent()
        .unwrap()
        .join(staged_path(&dir, &identity).file_name().unwrap());
    fs::create_dir(&legacy).unwrap();
    let record = legacy.join("restore.json");
    fs::write(&record, b"old record").unwrap();
    fs::rename(&member, legacy.join("payload")).unwrap();
    assert!(!member.exists());
    assert_eq!(
        recover::verdict(&deleting_row(&identity)),
        RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
    );
    assert_eq!(fs::read(&record).unwrap(), b"old record");
    assert_eq!(
        fs::read(legacy.join("payload/artifact.o")).unwrap(),
        b"legacy payload"
    );
    assert!(!staged_path(&dir, &identity).exists());
}

#[test]
fn a_file_backs_an_active_shared_mapping_after_its_descriptor_closes() {
    use std::{os::fd::AsRawFd, ptr::NonNull};

    struct Mapping(NonNull<libc::c_void>);
    impl Drop for Mapping {
        fn drop(&mut self) {
            // SAFETY: this is the live mapping created by the fixture below.
            unsafe { libc::munmap(self.0.as_ptr(), 4096) };
        }
    }

    let dir = TempDir::new("late-mapping");
    let (identity, member) = candidate(&dir);
    let path = member.join("artifact.o");
    fs::write(&path, [0; 4096]).unwrap();
    let mapping = RefCell::new(None::<Mapping>);
    let removal = check_removal(
        &identity,
        ANY_MTIME,
        &mut || {
            let file = fs::OpenOptions::new().read(true).write(true).open(&path)?;
            // SAFETY: the file has exactly 4096 bytes and the descriptor is
            // open for reading and writing.
            let address = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    4096,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    file.as_raw_fd(),
                    0,
                )
            };
            assert_ne!(address, libc::MAP_FAILED);
            *mapping.borrow_mut() = Some(Mapping(NonNull::new(address).unwrap()));
            Ok(())
        },
        &mut inert,
        &mut || {
            assert!(!path.exists());
            let mapping = mapping.borrow();
            let address = mapping.as_ref().unwrap().0.as_ptr();
            // SAFETY: the live shared mapping is writable for 4096 bytes.
            unsafe { address.cast::<u8>().write(23) };
            Ok(())
        },
    );
    assert_eq!(
        removal,
        Removal::Failed {
            code: "STAGED_IN_USE",
            reclaimed: 0,
        }
    );
    drop(mapping.into_inner());
    assert_eq!(fs::read(&path).unwrap()[0], 23);
}
