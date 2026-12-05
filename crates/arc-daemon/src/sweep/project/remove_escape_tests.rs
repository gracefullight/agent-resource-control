//! Full-path binding of a held leaf's parent: an ancestor that leaves the
//! payload during the multi-component lookup, after ARC opened it, keeps
//! the leaf in the vault for both the unlink and the production restore.
use super::super::hold::DURING_LOOKUP;
use super::{
    candidate,
    children::UnlinkHook,
    inert, ino,
    races::{deleting_row, staged_path},
    remove_at_barrier, GroupIdentity, Removal, TempDir,
};
use crate::sweep::project::recover;
use arc_storage::gc_ledger::RecoveryVerdict;
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

/// A member holding only `a/b/artifact.o`, so the first hold lookup walks
/// two components.
fn deep(dir: &TempDir) -> (GroupIdentity, PathBuf, u64) {
    let (identity, member) = candidate(dir);
    fs::create_dir_all(member.join("a/b")).unwrap();
    let leaf = member.join("a/b/artifact.o");
    fs::write(&leaf, b"before").unwrap();
    let inode = ino(&leaf);
    (identity, member, inode)
}

/// Install a lookup hook that counts component opens and, when `escape`
/// is set, moves `payload/a` to `escape` right after the first open, which
/// is the open of `a` itself.
fn lookup_hook(payload: &Path, escape: Option<PathBuf>) -> (UnlinkHook, Rc<Cell<u32>>) {
    let opens = Rc::new(Cell::new(0_u32));
    let hook = UnlinkHook::at(
        &DURING_LOOKUP,
        Box::new({
            let (opens, ancestor) = (Rc::clone(&opens), payload.join("a"));
            move || {
                opens.set(opens.get() + 1);
                if let (1, Some(escape)) = (opens.get(), escape.as_ref()) {
                    fs::rename(&ancestor, escape).unwrap();
                }
            }
        }),
    );
    (hook, opens)
}

fn kept() -> Removal {
    Removal::Failed {
        code: "STAGED_ENTRY_KEPT",
        reclaimed: 0,
    }
}

#[test]
fn an_ancestor_moved_during_the_unlink_lookup_keeps_the_held_leaf() {
    let dir = TempDir::new("lookup-unlink");
    let outside = TempDir::new("lookup-unlink-destination");
    let (identity, _, leaf_inode) = deep(&dir);
    let stage = staged_path(&dir, &identity);
    let escaped = outside.0.join("escaped");
    let (_hook, opens) = lookup_hook(&stage.join("payload"), Some(escaped.clone()));
    let result = remove_at_barrier(&identity, &mut inert);
    assert!(
        opens.get() >= 2,
        "the lookup opened `a`, then `b` through it"
    );
    // The descriptor walk still reached the recorded parent inode through
    // the escaped `a`; only the full-path binding refuses it.
    assert_eq!(result, kept());
    let held = stage.join("held");
    assert_eq!(fs::read(&held).unwrap(), b"before");
    assert_eq!(ino(&held), leaf_inode);
    assert!(stage.join("held.json").is_file() && stage.join("held.observed.json").is_file());
    assert!(escaped.join("b").is_dir());
    assert!(!escaped.join("b/artifact.o").exists());
    assert_eq!(
        recover::verdict(&deleting_row(&identity)),
        RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
    );
}

#[test]
fn an_ancestor_moved_during_the_restore_lookup_keeps_the_replacement() {
    let dir = TempDir::new("lookup-restore");
    let outside = TempDir::new("lookup-restore-destination");
    let (identity, _, leaf_inode) = deep(&dir);
    let stage = staged_path(&dir, &identity);
    let payload = stage.join("payload");
    let escaped = outside.0.join("escaped");
    let replacement = Rc::new(Cell::new(None::<u64>));
    // A closed replacement takes the leaf's name before the move, so the
    // hold goes back through the production restore.
    let _replace = UnlinkHook::install(Box::new({
        let (replacement, sub) = (Rc::clone(&replacement), payload.join("a/b"));
        move || {
            let incoming = sub.join("incoming.o");
            fs::write(&incoming, b"replacement").unwrap();
            replacement.set(Some(ino(&incoming)));
            fs::rename(&incoming, sub.join("artifact.o")).unwrap();
        }
    }));
    let (_hook, opens) = lookup_hook(&payload, Some(escaped.clone()));
    let result = remove_at_barrier(&identity, &mut inert);
    let replacement = replacement.get().expect("replacement substituted");
    assert_ne!(replacement, leaf_inode);
    assert!(opens.get() >= 2, "the restore lookup opened `a`, then `b`");
    assert_eq!(result, kept());
    // Nothing reached the escaped tree; the slot keeps the replacement's
    // exact bytes and inode with both records.
    assert!(escaped.join("b").is_dir());
    assert!(!escaped.join("b/artifact.o").exists());
    let held = stage.join("held");
    assert_eq!(fs::read(&held).unwrap(), b"replacement");
    assert_eq!(ino(&held), replacement);
    assert!(stage.join("held.json").is_file() && stage.join("held.observed.json").is_file());
    assert_eq!(
        recover::verdict(&deleting_row(&identity)),
        RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
    );
}

#[test]
fn a_stable_nested_trail_binds_for_unlink_and_restore() {
    // Unlink: the same two-component lookup on a stable path reclaims.
    let dir = TempDir::new("lookup-stable");
    let (identity, member, _) = deep(&dir);
    let (hook, opens) = lookup_hook(&staged_path(&dir, &identity).join("payload"), None);
    let result = remove_at_barrier(&identity, &mut inert);
    assert!(opens.get() >= 2, "the binding lookup ran");
    assert!(
        matches!(result, Removal::Removed(bytes) if bytes > 0),
        "{result:?}"
    );
    assert!(!member.exists());
    assert!(!staged_path(&dir, &identity).exists());
    drop(hook);

    // Restore: a replacement returns to its exact nested path.
    let dir = TempDir::new("lookup-stable-restore");
    let (identity, member, _) = deep(&dir);
    let payload = staged_path(&dir, &identity).join("payload");
    let replacement = Rc::new(Cell::new(None::<u64>));
    let _replace = UnlinkHook::install(Box::new({
        let (replacement, sub) = (Rc::clone(&replacement), payload.join("a/b"));
        move || {
            let incoming = sub.join("incoming.o");
            fs::write(&incoming, b"replacement").unwrap();
            replacement.set(Some(ino(&incoming)));
            fs::rename(&incoming, sub.join("artifact.o")).unwrap();
        }
    }));
    let (_hook, opens) = lookup_hook(&payload, None);
    let result = remove_at_barrier(&identity, &mut inert);
    assert!(opens.get() >= 2, "the restore lookup ran");
    assert_eq!(result, Removal::Changed(0));
    let file = member.join("a/b/artifact.o");
    assert_eq!(fs::read(&file).unwrap(), b"replacement");
    assert_eq!(ino(&file), replacement.get().unwrap());
    assert!(!staged_path(&dir, &identity).exists());
}

/// Whether the vault holds the leaf only under its retention link, as it
/// does during the final removal lookup.
fn retained_only(stage: &Path) -> bool {
    !stage.join("held").exists() && stage.join("held.keep").is_file()
}

#[test]
fn the_whole_payload_moved_during_the_final_removal_lookup_keeps_the_retained_copy() {
    let dir = TempDir::new("payload-unlink");
    let outside = TempDir::new("payload-unlink-destination");
    let (identity, _, leaf_inode) = deep(&dir);
    let stage = staged_path(&dir, &identity);
    let escaped = outside.0.join("payload");
    let opens = Rc::new(Cell::new(0_u32));
    let reached = Rc::new(Cell::new(false));
    // The first lookup binds before the slot unlink (opens 1-2); the final
    // lookup starts at open 3, after that unlink while `held.keep` holds
    // the bytes. The payload directory itself leaves the vault there.
    let _hook = UnlinkHook::at(
        &DURING_LOOKUP,
        Box::new({
            let (opens, reached, stage, escaped) = (
                Rc::clone(&opens),
                Rc::clone(&reached),
                stage.clone(),
                escaped.clone(),
            );
            move || {
                opens.set(opens.get() + 1);
                if opens.get() == 3 {
                    reached.set(retained_only(&stage));
                    fs::rename(stage.join("payload"), &escaped).unwrap();
                }
            }
        }),
    );
    let result = remove_at_barrier(&identity, &mut inert);
    assert!(opens.get() >= 3, "the final removal lookup ran");
    assert!(
        reached.get(),
        "the move hit the final lookup under held.keep"
    );
    assert_eq!(result, kept());
    // The private retention link still holds the exact bytes and inode,
    // and nothing in the moved payload was removed or restored.
    let keep = stage.join("held.keep");
    assert_eq!(fs::read(&keep).unwrap(), b"before");
    assert_eq!(ino(&keep), leaf_inode);
    assert!(stage.join("held.json").is_file() && stage.join("held.observed.json").is_file());
    assert!(escaped.join("a/b").is_dir());
    assert!(!escaped.join("a/b/artifact.o").exists());
    assert_eq!(
        recover::verdict(&deleting_row(&identity)),
        RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
    );
}

#[test]
fn the_whole_payload_moved_during_the_restore_lookup_keeps_the_replacement() {
    let dir = TempDir::new("payload-restore");
    let outside = TempDir::new("payload-restore-destination");
    let (identity, _, leaf_inode) = deep(&dir);
    let stage = staged_path(&dir, &identity);
    let payload = stage.join("payload");
    let escaped = outside.0.join("payload");
    let replacement = Rc::new(Cell::new(None::<u64>));
    let _replace = UnlinkHook::install(Box::new({
        let (replacement, sub) = (Rc::clone(&replacement), payload.join("a/b"));
        move || {
            let incoming = sub.join("incoming.o");
            fs::write(&incoming, b"replacement").unwrap();
            replacement.set(Some(ino(&incoming)));
            fs::rename(&incoming, sub.join("artifact.o")).unwrap();
        }
    }));
    // A changed entry skips the unlink lookups, so the first lookup is the
    // production restore's, after the observation became durable.
    let opens = Rc::new(Cell::new(0_u32));
    let reached = Rc::new(Cell::new(false));
    let _hook = UnlinkHook::at(
        &DURING_LOOKUP,
        Box::new({
            let (opens, reached, stage, escaped) = (
                Rc::clone(&opens),
                Rc::clone(&reached),
                stage.clone(),
                escaped.clone(),
            );
            move || {
                opens.set(opens.get() + 1);
                if opens.get() == 1 {
                    reached.set(
                        stage.join("held").is_file() && stage.join("held.observed.json").is_file(),
                    );
                    fs::rename(stage.join("payload"), &escaped).unwrap();
                }
            }
        }),
    );
    let result = remove_at_barrier(&identity, &mut inert);
    let replacement = replacement.get().expect("replacement substituted");
    assert_ne!(replacement, leaf_inode);
    assert!(reached.get(), "the move hit the observed restore lookup");
    assert_eq!(result, kept());
    // The moved payload received no restore; the slot keeps the exact
    // replacement with both records.
    assert!(escaped.join("a/b").is_dir());
    assert!(!escaped.join("a/b/artifact.o").exists());
    let held = stage.join("held");
    assert_eq!(fs::read(&held).unwrap(), b"replacement");
    assert_eq!(ino(&held), replacement);
    assert!(stage.join("held.json").is_file() && stage.join("held.observed.json").is_file());
    assert_eq!(
        recover::verdict(&deleting_row(&identity)),
        RecoveryVerdict::Failed("STAGED_ENTRY_KEPT".into())
    );
}
