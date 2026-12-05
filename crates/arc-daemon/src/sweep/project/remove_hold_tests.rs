//! Retained-leaf regressions: interruption after the leaf move (a rewrite
//! of the same inode or a different-inode replacement), restart
//! classification, a nested parent leaving the payload before the move, and
//! a write through a surviving hard link during the final lookup, and a
//! closed rewrite of an unwritable (unwatchable) file that restores its size,
//! modification time and mode.
use super::super::hold::{
    restore_retained, Location, AFTER_MOVE, AFTER_OBSERVED, BEFORE_UNLINK, DURING_LOOKUP,
};
use super::{
    candidate, child_watchdog,
    children::{fixture_command_in, UnlinkHook, INTERRUPTED, VERIFY_RESTART},
    inert, ino,
    races::{deleting_row, staged_path},
    remove_at_barrier, GroupIdentity, Removal, TempDir,
};
use crate::sweep::project::recover;
use arc_storage::gc_ledger::RecoveryVerdict;
use std::{
    cell::Cell,
    fs::{self, File, OpenOptions},
    io::Write,
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
};

const HOLD_IDENTITY: &str = "ARC_TEST_SWEEP_HOLD_IDENTITY";
const HOLD_STAGE: &str = "ARC_TEST_SWEEP_HOLD_STAGE";
const HOLD_NOTE: &str = "ARC_TEST_SWEEP_HOLD_NOTE";
/// `observed`: exit once the observation is durable; otherwise at the move.
const HOLD_EXIT: &str = "ARC_TEST_SWEEP_HOLD_EXIT";
/// `rewrite`: append to the leaf itself; otherwise substitute a replacement.
const HOLD_WRITE: &str = "ARC_TEST_SWEEP_HOLD_WRITE";

/// Child: at the leaf's pre-move hook a writer either rewrites the leaf in
/// place (the same inode) or substitutes a closed replacement (a different
/// inode), and notes the inode that now holds the name. The child exits as
/// soon as that entry has moved into the slot, or once the observed slot
/// identity is durable.
fn interrupt_after_move(identity: &GroupIdentity) {
    let stage = PathBuf::from(std::env::var_os(HOLD_STAGE).unwrap());
    let note = PathBuf::from(std::env::var_os(HOLD_NOTE).unwrap());
    let sub = stage.join("payload/sub");
    let rewrite = std::env::var_os(HOLD_WRITE).is_some_and(|write| write == "rewrite");
    let _write = UnlinkHook::install(Box::new(move || {
        let leaf = sub.join("artifact.o");
        if rewrite {
            let mut file = OpenOptions::new().append(true).open(&leaf).unwrap();
            file.write_all(b" rewritten").unwrap();
            fs::write(&note, ino(&leaf).to_string()).unwrap();
            return;
        }
        let incoming = sub.join("incoming.o");
        fs::write(&incoming, b"replacement").unwrap();
        fs::write(&note, ino(&incoming).to_string()).unwrap();
        fs::rename(&incoming, leaf).unwrap();
    }));
    let at = if std::env::var_os(HOLD_EXIT).is_some_and(|exit| exit == "observed") {
        &AFTER_OBSERVED
    } else {
        &AFTER_MOVE
    };
    let _exit = UnlinkHook::at(at, Box::new(|| std::process::exit(INTERRUPTED)));
    let _ = remove_at_barrier(identity, &mut inert);
    panic!("the interruption hook did not run");
}

/// Run the fixture child for `test` until its interruption, then return the
/// command for the restart checks, the stage and the inode the writer left
/// at the leaf's name.
fn interrupted(
    test: &str,
    write: &str,
    exit: &str,
    dir: &TempDir,
    identity: &GroupIdentity,
) -> (Command, PathBuf, u64) {
    let stage = dir
        .1
        .join("sweep-staging")
        .join(staged_path(dir, identity).file_name().unwrap());
    let note = dir.0.parent().unwrap().join("replacement-inode");
    let mut command = fixture_command_in(module_path!(), test, dir.0.parent().unwrap());
    command
        .env(HOLD_IDENTITY, identity.encode())
        .env(HOLD_STAGE, &stage)
        .env(HOLD_NOTE, &note)
        .env(HOLD_WRITE, write)
        .env(HOLD_EXIT, exit)
        .env(arc_core::ARC_DB_PATH, dir.1.join("arc.sqlite3"))
        .stdin(Stdio::null());
    let mut child = child_watchdog::Owned::spawn(&mut command).unwrap();
    assert_eq!(
        child.wait("interrupted hold").unwrap().code(),
        Some(INTERRUPTED)
    );
    let replacement = fs::read_to_string(&note).unwrap().parse().unwrap();
    (command, stage, replacement)
}

fn child_entry() -> Option<GroupIdentity> {
    let encoded = std::env::var(HOLD_IDENTITY).ok()?;
    let identity = GroupIdentity::decode(&encoded).unwrap();
    if std::env::var_os(VERIFY_RESTART).is_none() {
        interrupt_after_move(&identity);
    }
    assert_eq!(
        recover::verdict(&deleting_row(&identity)),
        RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
    );
    Some(identity)
}

/// A nested `sub/artifact.o` member whose leaf is the first to be purged.
fn nested(dir: &TempDir) -> (GroupIdentity, PathBuf, PathBuf, u64) {
    let (identity, member) = candidate(dir);
    fs::create_dir(member.join("sub")).unwrap();
    let leaf = member.join("sub/artifact.o");
    fs::write(&leaf, b"before").unwrap();
    let inode = ino(&leaf);
    (identity, member, leaf, inode)
}

#[test]
fn an_interrupted_replacement_hold_keeps_its_own_identity_after_restart() {
    if child_entry().is_some() {
        return;
    }
    let dir = TempDir::new("held-replacement");
    let (identity, member, _, leaf_inode) = nested(&dir);
    let (mut command, stage, replacement) = interrupted(
        stringify!(an_interrupted_replacement_hold_keeps_its_own_identity_after_restart),
        "replace",
        "move",
        &dir,
        &identity,
    );
    assert_ne!(
        replacement, leaf_inode,
        "the replacement is a different inode"
    );
    // The replacement left the payload; the slot holds its exact bytes and
    // identity, and the nested parent of its path is retained.
    assert!(!member.exists());
    assert!(stage.join("payload/sub").is_dir());
    assert!(!stage.join("payload/sub/artifact.o").exists());
    assert_eq!(fs::read(stage.join("held")).unwrap(), b"replacement");
    assert_eq!(ino(&stage.join("held")), replacement);
    let intent: serde_json::Value =
        serde_json::from_slice(&fs::read(stage.join("held.json")).unwrap()).unwrap();
    let path: Vec<Vec<u8>> = serde_json::from_value(intent["path"].clone()).unwrap();
    assert_eq!(path, [b"sub".to_vec(), b"artifact.o".to_vec()]);
    // No durable record may present the expected inode as the slot's
    // identity: only an observation of the slot itself names it.
    for record in ["held.json", "held.observed.json"] {
        let Ok(bytes) = fs::read(stage.join(record)) else {
            continue;
        };
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if let Some(inode) = value.get("inode") {
            assert_eq!(inode, replacement, "{record} names the slot's identity");
        }
    }

    command.env(VERIFY_RESTART, "1");
    let mut verify = |label: &str| {
        let mut child = child_watchdog::Owned::spawn(&mut command).unwrap();
        assert!(child.wait(label).unwrap().success(), "{label}");
    };
    verify("restart with the payload staged");
    // No observation became durable, so production restore refuses and the
    // expected inode is never taken as the slot's identity.
    assert!(restore(&stage, Location::Staged).is_err());
    fs::rename(stage.join("payload"), &member).unwrap();
    verify("restart after the member returned");
    assert!(restore(&stage, Location::Original).is_err());
    assert_eq!(fs::read(stage.join("held")).unwrap(), b"replacement");
    assert_eq!(ino(&stage.join("held")), replacement);
    assert!(!member.join("sub/artifact.o").exists());
}

#[test]
fn an_interrupted_same_inode_rewrite_hold_stays_retained_after_restart() {
    if child_entry().is_some() {
        return;
    }
    let dir = TempDir::new("held-rewrite");
    let (identity, member, _, leaf_inode) = nested(&dir);
    let (mut command, stage, noted) = interrupted(
        stringify!(an_interrupted_same_inode_rewrite_hold_stays_retained_after_restart),
        "rewrite",
        "move",
        &dir,
        &identity,
    );
    assert_eq!(noted, leaf_inode, "the writer rewrote the original inode");
    // The rewritten leaf left the payload; the slot is its only copy, with
    // the exact rewritten bytes and the original inode.
    assert!(!member.exists());
    assert!(stage.join("payload/sub").is_dir());
    assert!(!stage.join("payload/sub/artifact.o").exists());
    assert_eq!(fs::read(stage.join("held")).unwrap(), b"before rewritten");
    assert_eq!(ino(&stage.join("held")), leaf_inode);
    assert!(stage.join("held.json").is_file());
    assert!(!stage.join("held.observed.json").exists());

    command.env(VERIFY_RESTART, "1");
    let mut verify = |label: &str| {
        let mut child = child_watchdog::Owned::spawn(&mut command).unwrap();
        assert!(child.wait(label).unwrap().success(), "{label}");
    };
    verify("restart with the payload staged");
    // The expected inode matches the slot here, yet without a durable
    // observation production restore still refuses.
    assert!(restore(&stage, Location::Staged).is_err());
    fs::rename(stage.join("payload"), &member).unwrap();
    verify("restart after the member returned");
    assert!(restore(&stage, Location::Original).is_err());
    assert_eq!(fs::read(stage.join("held")).unwrap(), b"before rewritten");
    assert_eq!(ino(&stage.join("held")), leaf_inode);
    assert!(!member.join("sub/artifact.o").exists());
}

/// The production restore of a retained leaf into the member directory at
/// `location`: the staged payload, or the original path from the vault's
/// restore record.
fn restore(stage: &Path, location: Location) -> std::io::Result<()> {
    let vault = File::open(stage)?;
    restore_retained(vault.as_raw_fd(), location)
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn production_restore_returns_a_verified_slot_and_keeps_both_on_collision() {
    if child_entry().is_some() {
        return;
    }
    let dir = TempDir::new("held-restore");
    let (identity, member, leaf, leaf_inode) = nested(&dir);
    let (mut command, stage, replacement) = interrupted(
        stringify!(production_restore_returns_a_verified_slot_and_keeps_both_on_collision),
        "replace",
        "observed",
        &dir,
        &identity,
    );
    let observed = stage.join("held.observed.json");
    let record: serde_json::Value = serde_json::from_slice(&fs::read(&observed).unwrap()).unwrap();
    assert_eq!(record["inode"], replacement);
    assert_eq!(record["intent"]["expected_inode"], leaf_inode);
    command.env(VERIFY_RESTART, "1");
    let mut child = child_watchdog::Owned::spawn(&mut command).unwrap();
    assert!(child
        .wait("restart with an observed hold")
        .unwrap()
        .success());
    fs::rename(stage.join("payload"), &member).unwrap();

    // A conflicting observation or a legacy intent restores nothing.
    let original = fs::read(&observed).unwrap();
    let conflicting = String::from_utf8(original.clone()).unwrap().replace(
        &format!("\"inode\":{replacement}"),
        &format!("\"inode\":{leaf_inode}"),
    );
    assert_ne!(conflicting.as_bytes(), original);
    fs::write(&observed, conflicting).unwrap();
    assert!(restore(&stage, Location::Original).is_err());
    fs::write(&observed, &original).unwrap();
    let intent = stage.join("held.json");
    let current = fs::read(&intent).unwrap();
    fs::write(
        &intent,
        br#"{"format":"arc-project-sweep-hold-v1","slot":"held"}"#,
    )
    .unwrap();
    assert!(restore(&stage, Location::Original).is_err());
    fs::write(&intent, &current).unwrap();

    // An occupied destination keeps both entries and the records.
    fs::write(&leaf, b"occupant").unwrap();
    let occupant = ino(&leaf);
    assert!(restore(&stage, Location::Original).is_err());
    assert_eq!(fs::read(&leaf).unwrap(), b"occupant");
    assert_eq!(ino(&leaf), occupant);
    assert_eq!(fs::read(stage.join("held")).unwrap(), b"replacement");
    assert_eq!(ino(&stage.join("held")), replacement);
    assert!(observed.is_file() && intent.is_file());

    // With the name vacant, the observed bytes reach the recorded path.
    fs::remove_file(&leaf).unwrap();
    restore(&stage, Location::Original).unwrap();
    assert_eq!(fs::read(&leaf).unwrap(), b"replacement");
    assert_eq!(ino(&leaf), replacement);
    assert_eq!(names(&stage), ["restore.json"]);
}

#[test]
fn a_nested_parent_moved_out_of_the_payload_before_the_leaf_move_keeps_the_leaf() {
    let dir = TempDir::new("escaped-parent");
    let outside = TempDir::new("escaped-destination");
    let (identity, member, _, leaf_inode) = nested(&dir);
    let stage = staged_path(&dir, &identity);
    let escaped = outside.0.join("escaped");
    let fired = Rc::new(Cell::new(0_u32));
    // ARC already holds the nested parent's descriptor; the parent leaves
    // the payload immediately before the leaf's move into the slot.
    let _hook = UnlinkHook::install(Box::new({
        let (fired, sub, escaped) = (
            Rc::clone(&fired),
            stage.join("payload/sub"),
            escaped.clone(),
        );
        move || {
            fired.set(fired.get() + 1);
            if fired.get() == 1 {
                fs::rename(&sub, &escaped).unwrap();
            }
        }
    }));
    let result = remove_at_barrier(&identity, &mut inert);
    assert_eq!(fired.get(), 1, "the pre-move hook fired once");
    assert_eq!(
        result,
        Removal::Failed {
            code: "STAGED_ENTRY_KEPT",
            reclaimed: 0
        }
    );
    // The exact leaf survives in the slot; nothing was restored through the
    // escaped descriptor and nothing was unlinked.
    let held = stage.join("held");
    assert_eq!(fs::read(&held).unwrap(), b"before");
    assert_eq!(ino(&held), leaf_inode);
    assert!(escaped.is_dir());
    assert!(!escaped.join("artifact.o").exists());
    assert!(member.is_dir() && !member.join("sub").exists());
    assert_eq!(
        recover::verdict(&deleting_row(&identity)),
        RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
    );
}

#[test]
fn a_write_through_a_surviving_hard_link_during_the_final_lookup_keeps_the_entry() {
    let dir = TempDir::new("linked-write");
    let (identity, member, leaf, leaf_inode) = nested(&dir);
    // A second name outside the member survives every ARC unlink.
    let external = dir.0.parent().unwrap().join("external.o");
    fs::hard_link(&leaf, &external).unwrap();
    let stage = staged_path(&dir, &identity);
    let opens = Rc::new(Cell::new(0_u32));
    let wrote = Rc::new(Cell::new(false));
    // `sub` is one component, so open 1 is the first binding lookup and
    // open 2 the final one, after the slot unlink while only `held.keep`
    // names the leaf in the vault. The writer opens, appends and closes.
    let _hook = UnlinkHook::at(
        &DURING_LOOKUP,
        Box::new({
            let (opens, wrote, stage, external) = (
                Rc::clone(&opens),
                Rc::clone(&wrote),
                stage.clone(),
                external.clone(),
            );
            move || {
                opens.set(opens.get() + 1);
                if opens.get() == 2 {
                    assert!(!stage.join("held").exists() && stage.join("held.keep").is_file());
                    let mut file = OpenOptions::new().append(true).open(&external).unwrap();
                    file.write_all(b" rewritten").unwrap();
                    drop(file);
                    wrote.set(true);
                }
            }
        }),
    );
    let result = remove_at_barrier(&identity, &mut inert);
    assert!(wrote.get(), "the writer ran during the final lookup");
    assert_eq!(result, Removal::Changed(0));
    // The registered entry itself holds the exact rewritten bytes and the
    // original inode; the external name alone would not prove this.
    let registered = member.join("sub/artifact.o");
    assert_eq!(fs::read(&registered).unwrap(), b"before rewritten");
    assert_eq!(ino(&registered), leaf_inode);
    assert_eq!(ino(&external), leaf_inode);
    assert!(!stage.exists());
}

/// Make the mode-0 file at `path` writable, rewrite it in place with
/// `bytes` (same length), restore its modification time and mode, then
/// close it: only its status change time records the write.
fn closed_rewrite(path: &Path, bytes: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    let before = fs::symlink_metadata(path).unwrap();
    assert_eq!(before.len(), bytes.len() as u64);
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    let mut file = OpenOptions::new().write(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
    file.set_modified(before.modified().unwrap()).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    drop(file);
    let after = fs::symlink_metadata(path).unwrap();
    assert_eq!(after.modified().unwrap(), before.modified().unwrap());
    assert_eq!(
        (after.len(), after.permissions().mode() & 0o777),
        (before.len(), 0)
    );
}

/// An unwritable file rewritten (and closed) at `slot`, where `path` names
/// it, is never removed: it returns to the member with the new bytes.
fn unwritable_rewrite_is_kept(
    label: &str,
    slot: &'static std::thread::LocalKey<super::super::hold::Hook>,
    held: bool,
) {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new(label);
    let (identity, member) = candidate(&dir);
    let leaf = member.join("secret.bin");
    fs::write(&leaf, b"original-bytes").unwrap();
    fs::set_permissions(&leaf, fs::Permissions::from_mode(0o000)).unwrap();
    let inode = ino(&leaf);
    let stage = staged_path(&dir, &identity);
    let wrote = Rc::new(Cell::new(false));
    let _hook = UnlinkHook::at(
        slot,
        Box::new({
            let (wrote, stage) = (Rc::clone(&wrote), stage.clone());
            move || {
                let path = if held {
                    stage.join("held")
                } else {
                    stage.join("payload/secret.bin")
                };
                closed_rewrite(&path, b"REWRITTEN-DATA");
                wrote.set(true);
            }
        }),
    );
    let result = remove_at_barrier(&identity, &mut inert);
    assert!(wrote.get(), "the writer ran");
    assert_eq!(result, Removal::Changed(0));
    assert_eq!(ino(&leaf), inode);
    fs::set_permissions(&leaf, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read(&leaf).unwrap(), b"REWRITTEN-DATA");
    assert!(!stage.exists());
}

#[test]
fn a_closed_rewrite_of_an_unwritable_file_before_its_move_keeps_it() {
    unwritable_rewrite_is_kept("unwritable-before", &BEFORE_UNLINK, false);
}

#[test]
fn a_closed_rewrite_of_an_unwritable_file_after_its_move_keeps_it() {
    unwritable_rewrite_is_kept("unwritable-after", &AFTER_OBSERVED, true);
}
