//! NFR-016 item 4, DEC-023 item 12, SRS §7.4 item 1 ("after the same
//! consent as install"): with ARC really installed (full mode, the
//! claude-code adapter, a running daemon), `arcctl setup uninstall` without
//! a terminal and without `--yes`, with an interactive `n`, and with
//! `--dry-run` each remove nothing and call no launchctl; only an approved
//! `--yes` boots the login service out.
use crate::{
    coordination,
    policy_daemon::{Mode, PolicyDaemon},
    rig::{
        daemon_setup_status, domain, interval_store, snapshot, start_settled, stderr, stdout, Rig,
        LABEL,
    },
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::FileTypeExt,
    path::{Path, PathBuf},
};

type Tree = BTreeMap<PathBuf, Option<Vec<u8>>>;

/// [`snapshot`] of `root` that also holds a live Unix socket (the running
/// daemon's IPC socket), recorded by a fixed marker so its presence is
/// still compared.
fn snapshot_live(root: &Path) -> Tree {
    let mut found = Tree::new();
    walk_live(root, root, &mut found);
    found
}

fn walk_live(root: &Path, dir: &Path, found: &mut Tree) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let relative = path.strip_prefix(root).unwrap().to_path_buf();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            found.insert(relative, None);
            walk_live(root, &path, found);
        } else if kind.is_socket() {
            found.insert(relative, Some(b"<unix socket>".to_vec()));
        } else if kind.is_symlink() {
            let target = fs::read_link(&path).unwrap();
            found.insert(relative, Some(target.into_os_string().into_encoded_bytes()));
        } else {
            found.insert(relative, Some(fs::read(&path).unwrap()));
        }
    }
}

const UNINSTALL_NOTICE: &str = "ARC uninstall notice. Nothing has been removed yet.";

/// The root snapshot without the only files a running ARC daemon itself
/// rewrites between snapshots: its own database and the database's SQLite
/// sidecars (`arc.sqlite3`, `arc.sqlite3-wal`, `arc.sqlite3-shm`,
/// `arc.sqlite3-journal`), and its attribution interval store with the same
/// sidecars (`.arc.sqlite3.attribution/intervals.sqlite3`). That store is
/// runtime state of the same kind: a second SQLite database the daemon owns
/// beside its own (`IntervalStore::beside`), which the daemon's Meter thread
/// rewrites on every due attribution pass without any request, closing one
/// interval and moving its frontier in one transaction
/// (`process_attribution::pass`), every idle cadence (15 s, `due`). So a later
/// pass can commit inside a refusal window of any length; the first pass is
/// waited for before the first snapshot (`rig::start_settled`). The store's
/// directory and the lifecycle witness beside it (written only when a scanner
/// starts and at a clean exit) stay compared. Every excluded path except a
/// rollback `-journal` (present only while a transaction is open) is returned
/// so the caller asserts it still exists. No non-ARC file and nothing under
/// HOME is ever excluded; the daemon's static advertisement files and its IPC
/// socket (as a marker) are compared. The harness's own `interactive.out` is
/// removed by [`Rig::interactive`] before it returns, so it never appears.
fn stable_snapshot(rig: &Rig) -> (Tree, Vec<PathBuf>) {
    let database = rig.daemon.database();
    let db_name = database.file_name().unwrap().to_str().unwrap().to_owned();
    let db_dir = database
        .parent()
        .unwrap()
        .strip_prefix(rig.root())
        .unwrap()
        .to_path_buf();
    let store = interval_store(database);
    let store_dir = store.parent().unwrap().strip_prefix(rig.root()).unwrap();
    let store_name = store.file_name().unwrap().to_str().unwrap();
    let mut excluded = Vec::new();
    let mut found = snapshot_live(rig.root());
    found.retain(|path, _| {
        let name = path.file_name().unwrap().to_str().unwrap();
        let parent = path.parent().unwrap_or(Path::new(""));
        let sidecar = |dir: &Path, file: &str| {
            parent == dir
                && ["", "-wal", "-shm", "-journal"]
                    .iter()
                    .any(|suffix| name == format!("{file}{suffix}"))
        };
        let exclude = !path.starts_with("home")
            && (sidecar(&db_dir, &db_name) || sidecar(store_dir, store_name));
        if exclude && !name.ends_with("-journal") {
            excluded.push(path.clone());
        }
        !exclude
    });
    (found, excluded)
}

/// The stable snapshot equals `expected`, and every excluded ARC file of
/// `expected_excluded` still exists.
fn assert_unchanged(rig: &Rig, expected: &Tree, expected_excluded: &[PathBuf], case: &str) {
    let (now, _) = stable_snapshot(rig);
    assert_eq!(&now, expected, "{case}: the fixture tree changed");
    for path in expected_excluded {
        assert!(
            rig.root().join(path).exists(),
            "{case}: {} was removed",
            path.display()
        );
    }
}

/// Everything a real install leaves that an early-return uninstall could
/// not fake: the plist, the install prefix, the setup state, ARC's
/// claude-code plugin entry and a daemon that answers.
fn assert_installed(rig: &Rig, case: &str) {
    assert!(rig.plist().is_file(), "{case}: plist");
    for name in ["arcctl", "arc-daemon"] {
        assert!(rig.prefix().join(name).is_file(), "{case}: prefix {name}");
    }
    assert!(rig.state().is_file(), "{case}: setup state");
    assert!(rig.daemon.database().is_file(), "{case}: database");
    let claude: Value =
        serde_json::from_slice(&fs::read(rig.home().join(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(
        claude["enabledPlugins"]["arc@arc-local"], true,
        "{case}: ARC's claude-code entry"
    );
    assert_eq!(
        daemon_setup_status(rig)["mode"],
        "full",
        "{case}: the daemon still answers"
    );
}

#[test]
fn nfr_016_dec_023_uninstall_after_install_refuses_without_consent_and_writes_nothing() {
    let _serial = coordination::serial();
    let rig = Rig::new(PolicyDaemon::prepare(Mode::Production));
    let home_before = snapshot(rig.home());

    // 1. A real full-mode install with one adapter, then the daemon.
    let install = rig.arcctl(&["setup", "install", "--yes", "--vendor", "claude-code"]);
    assert!(install.status.success(), "{install:?}");
    assert!(stdout(&install).contains("Installed ARC (full mode)."));
    let plist = rig.plist().display().to_string();
    let calls = rig.launchctl_calls();
    assert_eq!(calls, [format!("bootstrap {} {plist}", domain())]);
    let rig = Rig {
        daemon: start_settled(rig.daemon),
        log: rig.log,
    };
    assert_installed(&rig, "after install");
    let (after_install, excluded) = stable_snapshot(&rig);
    assert!(
        !excluded.is_empty(),
        "the running daemon's database is excluded"
    );

    // 2. No terminal, no --yes.
    let refused = rig.arcctl(&["setup", "uninstall"]);
    assert!(!refused.status.success(), "{refused:?}");
    assert!(
        stdout(&refused).starts_with(UNINSTALL_NOTICE),
        "{refused:?}"
    );
    assert!(
        stderr(&refused).starts_with("SETUP_CONFIRMATION_REQUIRED\n"),
        "{refused:?}"
    );
    assert!(stderr(&refused).contains("Nothing was removed."));
    assert_unchanged(&rig, &after_install, &excluded, "no TTY, no --yes");
    assert_eq!(rig.launchctl_calls(), calls, "no TTY: no bootout");
    assert_installed(&rig, "no TTY, no --yes");

    // 3. An interactive `n` at the prompt.
    let declined = rig.interactive("n", &["setup", "uninstall"]);
    let text = stdout(&declined);
    assert!(!declined.status.success(), "{declined:?}");
    let prompt = text.find("Proceed with uninstall? [y/N]").expect("prompt");
    assert!(text.find(UNINSTALL_NOTICE).unwrap() < prompt, "{text}");
    assert!(text.contains("SETUP_CANCELLED"), "{text}");
    assert!(text.contains("Nothing was removed."), "{text}");
    assert_unchanged(&rig, &after_install, &excluded, "declined");
    assert_eq!(rig.launchctl_calls(), calls, "declined: no bootout");
    assert_installed(&rig, "declined");

    // 4. A dry run plans the bootout of the installed service only.
    let dry = rig.arcctl(&["setup", "uninstall", "--dry-run"]);
    assert!(dry.status.success(), "{dry:?}");
    let text = stdout(&dry);
    assert!(text.starts_with(UNINSTALL_NOTICE), "{text}");
    assert!(
        text.contains(&format!(
            "bootout {}/{LABEL}, then remove {plist}\n",
            domain()
        )),
        "{text}"
    );
    assert!(text.ends_with("Dry run: nothing was removed.\n"), "{text}");
    assert_unchanged(&rig, &after_install, &excluded, "dry run");
    assert_eq!(rig.launchctl_calls(), calls, "dry run: no bootout");
    assert_installed(&rig, "dry run");

    // 5. The approved uninstall boots the service out and restores HOME.
    let approved = rig.arcctl(&["setup", "uninstall", "--yes"]);
    assert!(approved.status.success(), "{approved:?}");
    assert!(stdout(&approved).contains("Uninstalled ARC.\n"));
    assert_eq!(
        rig.launchctl_calls(),
        [
            format!("bootstrap {} {plist}", domain()),
            format!("bootout {}/{LABEL}", domain())
        ]
    );
    assert!(!rig.plist().exists() && !rig.prefix().exists() && !rig.state().exists());
    assert_eq!(snapshot(rig.home()), home_before);
}
