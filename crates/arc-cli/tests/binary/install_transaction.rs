//! Lane B cases (VND-010 item 1, AT-PLG-03 items 1-2): update rollback and
//! cancel restore for Claude Code, Codex and Cursor. Faults come only from
//! filesystem state and synchronization the test owns (a held vendor lock,
//! a concurrent change between snapshot and commit, SIGINT/SIGTERM while
//! the installer is held), paired with the existing `cfg(test)` checkpoint
//! hooks for the in-window signal under `sigprocmask`. In each case the
//! other two vendors' installed settings stay byte-identical. Shared
//! fixtures: `install_consent::Fixture`.
//!
//! Every case is an update: the three vendors are first installed into one
//! workspace from another arcctl path, then the built arcctl updates one.
use super::{
    hooks::{claude, codex, cursor, HookContext, InstallAction, Scope},
    install_consent::{await_text, unlocked, Fixture, Held, Vendor, VENDORS},
};
use std::{fs, os::unix::process::ExitStatusExt, path::Path};

const RESTORED: &str = "No change made; previous settings restored.";
const VERIFY_FAILED: &str =
    "The written hook settings did not match what ARC prepared (post-write verification failed).";

fn context(executable: &Path) -> HookContext {
    HookContext {
        executable: Some(executable.to_path_buf()),
    }
}

fn new_context() -> HookContext {
    context(Path::new(env!("CARGO_BIN_EXE_arcctl")))
}

/// Install all three vendors into the workspace from the old arcctl path.
fn installed_from_another_path(label: &str) -> Fixture {
    let fixture = Fixture::new(label);
    let old = context(&fixture.old_executable());
    for vendor in VENDORS {
        configure(vendor, &fixture.workspace, &old).unwrap();
    }
    fixture
}

fn configure(vendor: Vendor, workspace: &Path, context: &HookContext) -> Result<(), &'static str> {
    let action = InstallAction::Install;
    let scope = Scope::Workspace;
    match vendor.name {
        "claude" => claude::configure(action, scope, Some(workspace), context),
        "codex" => codex::configure(action, scope, Some(workspace), context),
        _ => cursor::configure(action, scope, Some(workspace), context),
    }
}

/// The update with the existing `cfg(test)` hook: Claude Code and Codex
/// `before_replace` (after the identity write, before the settings commit),
/// Cursor `before_check` (after the prepared file, before publication).
fn update_with(vendor: Vendor, workspace: &Path, hook: impl FnOnce()) -> Result<(), &'static str> {
    let (action, scope, context) = (InstallAction::Install, Scope::Workspace, new_context());
    let workspace = Some(workspace);
    match vendor.name {
        "claude" => claude::configure_with_checkpoint(
            action,
            scope,
            workspace,
            &context,
            || {},
            || {},
            hook,
        ),
        "codex" => {
            codex::configure_with_checkpoint(action, scope, workspace, &context, || {}, || {}, hook)
        }
        _ => cursor::configure_intercepted(action, scope, workspace, &context, || {}, hook),
    }
}

/// After a refused update: the previous settings, identity and lock bytes,
/// no ARC temporary, no held lock and the other vendors unchanged. A plain
/// retry then updates, so the restored pair is consistent.
fn assert_restored(fixture: &Fixture, vendor: Vendor, previous: &[Option<Vec<u8>>; 3]) {
    let root = &fixture.workspace;
    assert_eq!(&vendor.state(root), previous, "{}", vendor.name);
    assert!(
        vendor.temporaries(root).is_empty(),
        "{:?}",
        vendor.temporaries(root)
    );
    assert!(unlocked(&vendor.lock_in(root)), "{}", vendor.name);
}

fn assert_retry_updates(fixture: &Fixture, vendor: Vendor, previous: &[Option<Vec<u8>>; 3]) {
    let root = &fixture.workspace;
    configure(vendor, root, &new_context()).unwrap();
    let settings = String::from_utf8(fs::read(vendor.settings_in(root)).unwrap()).unwrap();
    assert!(
        settings.contains(env!("CARGO_BIN_EXE_arcctl")),
        "{settings}"
    );
    assert_ne!(&vendor.state(root)[0], &previous[0]);
}

fn prepared_temporary(vendor: Vendor, root: &Path) -> std::path::PathBuf {
    let names = vendor.temporaries(root);
    assert_eq!(names.len(), 1, "{}: {names:?}", vendor.name);
    root.join(vendor.dir).join(&names[0])
}

/// VND-010 item 1: the bytes ARC publishes fail the read-back after commit
/// (the test rewrites ARC's prepared file just before publication). Each
/// installer restores the previous settings, identity and owner record and
/// fails with the verification cause.
#[test]
fn vnd_010_post_write_verification_failure_restores_the_previous_pair() {
    for vendor in VENDORS {
        let fixture = installed_from_another_path("install-transaction-verify");
        let previous = vendor.state(&fixture.workspace);
        let others = vendor.others(&fixture.workspace);
        let root = fixture.workspace.clone();
        let error = update_with(vendor, &fixture.workspace, || {
            fs::write(prepared_temporary(vendor, &root), b"{\"tampered\":true}").unwrap();
        })
        .unwrap_err();
        assert_eq!(
            error,
            format!("{VERIFY_FAILED} {RESTORED}"),
            "{}",
            vendor.name
        );
        assert_restored(&fixture, vendor, &previous);
        assert_eq!(vendor.others(&fixture.workspace), others, "{}", vendor.name);
        assert_retry_updates(&fixture, vendor, &previous);
        assert_eq!(vendor.others(&fixture.workspace), others, "{}", vendor.name);
    }
}

/// VND-010 item 1: another writer republishes the settings file (same
/// bytes, new inode, as an editor's atomic save) between ARC's snapshot and
/// its commit. The update is refused and ARC's identity write is undone.
#[test]
fn vnd_010_concurrent_change_between_snapshot_and_commit_restores_the_previous_pair() {
    for vendor in VENDORS {
        let fixture = installed_from_another_path("install-transaction-concurrent");
        let previous = vendor.state(&fixture.workspace);
        let others = vendor.others(&fixture.workspace);
        let settings = vendor.settings_in(&fixture.workspace);
        let error = update_with(vendor, &fixture.workspace, || {
            let editor = settings.with_extension("editor-save");
            fs::copy(&settings, &editor).unwrap();
            fs::rename(&editor, &settings).unwrap();
        })
        .unwrap_err();
        assert!(error.contains("changed during the update"), "{error}");
        assert!(error.ends_with(RESTORED), "{error}");
        assert_restored(&fixture, vendor, &previous);
        assert_eq!(vendor.others(&fixture.workspace), others, "{}", vendor.name);
        assert_retry_updates(&fixture, vendor, &previous);
        assert_eq!(vendor.others(&fixture.workspace), others, "{}", vendor.name);
    }
}

/// AT-PLG-03 items 1-2, in-window half: a real SIGINT or SIGTERM delivered
/// to the installing thread through the existing checkpoint hook arrives
/// inside the `sigprocmask` window, after the identity write and before the
/// commit. The installer finishes the window, then restores the previous
/// bytes exactly and fails; the signal does not terminate the process.
#[test]
fn at_plg_03_a_real_signal_in_the_masked_window_restores_the_previous_pair() {
    for vendor in VENDORS {
        for (signal, cause) in [
            (libc::SIGINT, "Install cancelled by SIGINT."),
            (libc::SIGTERM, "Install cancelled by SIGTERM."),
        ] {
            let fixture = installed_from_another_path("install-transaction-window");
            let previous = vendor.state(&fixture.workspace);
            let others = vendor.others(&fixture.workspace);
            let error = update_with(vendor, &fixture.workspace, || {
                // Thread-directed: only this masked thread may receive it.
                // SAFETY: pthread_self names the live calling thread.
                assert_eq!(
                    unsafe { libc::pthread_kill(libc::pthread_self(), signal) },
                    0
                );
            })
            .unwrap_err();
            assert_eq!(error, format!("{cause} {RESTORED}"), "{}", vendor.name);
            assert_restored(&fixture, vendor, &previous);
            assert_eq!(vendor.others(&fixture.workspace), others, "{}", vendor.name);
            assert_retry_updates(&fixture, vendor, &previous);
        }
    }
}

/// AT-PLG-03 items 1-2, built-binary half: SIGINT or SIGTERM reaches built
/// arcctl while it waits at the vendor lock the test holds, after its
/// notice. The process ends by that signal and leaves the previous bytes,
/// no `.arc-*.tmp`, an unchanged and unheld lock sidecar and the other two
/// vendors byte-identical. Without a signal the same update then succeeds.
#[test]
fn at_plg_03_sigint_and_sigterm_at_the_held_lock_leave_the_previous_bytes() {
    for vendor in VENDORS {
        let fixture = installed_from_another_path("install-transaction-signal");
        let workspace = fixture.workspace.to_str().unwrap().to_owned();
        let args = [
            "hooks",
            "install",
            vendor.name,
            "--scope",
            "workspace",
            "--workspace",
            &workspace,
        ];
        let previous = vendor.state(&fixture.workspace);
        let others = vendor.others(&fixture.workspace);
        for signal in [libc::SIGINT, libc::SIGTERM] {
            let held = Held::new(&vendor.lock_in(&fixture.workspace));
            let (mut child, log) = fixture.start(&args, &format!("{}-{signal}", vendor.name));
            await_text(
                &mut child,
                &log,
                &format!(
                    "Undo: arcctl hooks uninstall {} --scope workspace",
                    vendor.name
                ),
            );
            // SAFETY: the child is owned and has not been reaped.
            assert_eq!(
                unsafe { libc::kill(child.child.id() as libc::pid_t, signal) },
                0
            );
            let status = child.wait("arcctl hooks install").unwrap();
            assert_eq!(status.signal(), Some(signal), "{}: {status}", vendor.name);
            drop(held);
            assert_restored(&fixture, vendor, &previous);
            assert_eq!(vendor.others(&fixture.workspace), others, "{}", vendor.name);
        }
        let output = fixture.run(&args);
        assert!(output.status.success(), "{}: {output:?}", vendor.name);
        assert_ne!(vendor.state(&fixture.workspace)[0], previous[0]);
        assert_eq!(vendor.others(&fixture.workspace), others, "{}", vendor.name);
    }
}

/// Arm the vendor's one-shot fault that runs after ARC's settings bytes are
/// published and before the installer removes its temporary.
fn after_publish(vendor: Vendor, target: &Path, hook: impl FnOnce(&Path) + 'static) {
    let fault = (
        target.to_path_buf(),
        Box::new(hook) as Box<dyn FnOnce(&Path)>,
    );
    match vendor.name {
        "claude" => claude::installer::transaction::AFTER_PUBLISH
            .with(|armed| *armed.borrow_mut() = Some(fault)),
        _ => codex::installer::transaction::AFTER_PUBLISH
            .with(|armed| *armed.borrow_mut() = Some(fault)),
    }
}

/// Cycle 41 follow-up repair: Claude Code and Codex journal the settings
/// file before publishing it. ARC's bytes are published, then the cleanup
/// step fails (the test removes the temporary, so its removal fails). For a
/// fresh install and for an update, the installer restores the previous
/// settings and identity bytes from the journal, leaves no temporary or
/// held lock and fails with the cleanup cause; a retry then installs.
#[test]
fn journal_restores_the_previous_settings_when_cleanup_fails_after_publish() {
    for vendor in VENDORS.into_iter().filter(|vendor| vendor.name != "cursor") {
        let name = if vendor.name == "claude" {
            "Claude"
        } else {
            "Codex"
        };
        for update in [false, true] {
            let fixture = if update {
                installed_from_another_path("install-transaction-cleanup")
            } else {
                Fixture::new("install-transaction-cleanup")
            };
            let root = fixture.workspace.clone();
            let previous = vendor.state(&root);
            let others = vendor.others(&root);
            let published = std::rc::Rc::new(std::cell::RefCell::new(None));
            let (seen, settings) = (published.clone(), vendor.settings_in(&root));
            after_publish(vendor, &vendor.settings_in(&root), move |temporary| {
                *seen.borrow_mut() = Some(fs::read(&settings).unwrap());
                fs::remove_file(temporary).unwrap();
            });
            let error = configure(vendor, &root, &new_context()).unwrap_err();
            assert_eq!(
                error,
                format!("Cannot finish {name} settings update. {RESTORED}"),
                "{} update={update}",
                vendor.name
            );
            // ARC's bytes really were in place when the cleanup failed.
            let published = published.borrow_mut().take().expect("fault ran");
            assert!(
                String::from_utf8(published)
                    .unwrap()
                    .contains(env!("CARGO_BIN_EXE_arcctl")),
                "{}",
                vendor.name
            );
            if update {
                assert_restored(&fixture, vendor, &previous);
            } else {
                // A fresh install keeps only its lock sidecar.
                assert_eq!(vendor.state(&root)[..2], previous[..2], "{}", vendor.name);
                assert!(vendor.temporaries(&root).is_empty());
                assert!(unlocked(&vendor.lock_in(&root)));
            }
            assert_eq!(vendor.others(&root), others, "{}", vendor.name);
            assert_retry_updates(&fixture, vendor, &previous);
        }
    }
}
