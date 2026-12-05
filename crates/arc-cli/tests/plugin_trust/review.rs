//! R-016 item 2: built `arcctl hooks install` reviews the arcctl binary it
//! will register and the target settings path before any write. A failed
//! check is refused as `UNTRUSTED_ADAPTER` with an actionable message and
//! zero bytes written to any settings, identity, lock or backup path; each
//! review is recorded in `adapter_installations` through the real daemon.
//!
//! A binary owned by another non-root user cannot be produced without
//! privilege (an unprivileged test cannot chown), so the owner check is
//! covered by the `trust_review` unit test of its predicate instead.
use super::{coordination, instrumentation, rows, Daemon};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const VENDORS: [(&str, &str, &str); 3] = [
    ("claude", "claude-code", ".claude/settings.json"),
    ("codex", "codex", ".codex/hooks.json"),
    ("cursor", "cursor", ".cursor/hooks.json"),
];

/// Every path and file content under `root`.
fn snapshot(root: &Path) -> BTreeSet<(PathBuf, Vec<u8>)> {
    let mut entries = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                pending.push(path.clone());
            }
            let bytes = if meta.is_file() {
                fs::read(&path).unwrap()
            } else {
                Vec::new()
            };
            entries.insert((path, bytes));
        }
    }
    entries
}

/// `arcctl` at `binary` with only the daemon fixture's configuration.
fn install(daemon: &Daemon, binary: &Path, vendor: &str, extra: &[&str]) -> Output {
    let mut command = Command::new(binary);
    command
        .args(["hooks", "install", vendor, "--scope", "user"])
        .args(extra)
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", &daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
        .env(arc_core::ARC_DB_PATH, &daemon.fixture.database)
        .current_dir(&daemon.home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    instrumentation::forward(&mut command);
    daemon.output(&mut command, "arcctl hooks install")
}

/// A copy of built arcctl with `mode`, outside HOME.
fn copy_with_mode(daemon: &Daemon, mode: u32) -> PathBuf {
    let dir = daemon.fixture.root.join(format!("bin-{mode:o}"));
    fs::create_dir_all(&dir).unwrap();
    let binary = dir.join("arcctl");
    fs::copy(env!("CARGO_BIN_EXE_arcctl"), &binary).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(mode)).unwrap();
    binary
}

/// `adapter_installations` rows, oldest first.
fn installations(daemon: &Daemon) -> Vec<serde_json::Value> {
    rows(
        &daemon.fixture.database,
        "SELECT vendor, scope, settings_path, binary_path, binary_canonical_path,
         binary_sha256, outcome, failed_check FROM adapter_installations ORDER BY id",
    )
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// Assert one refused install: exit failure, the actionable
/// `UNTRUSTED_ADAPTER` message, zero bytes written under HOME and one
/// `refused` row naming the check.
fn assert_refused(daemon: &Daemon, binary: &Path, check: &str, needles: &[&str]) {
    for (vendor, vendor_id, _) in VENDORS {
        let before = snapshot(&daemon.home);
        let recorded = installations(daemon).len();
        let output = install(daemon, binary, vendor, &[]);
        let text = stderr(&output);
        assert_eq!(output.status.code(), Some(1), "{vendor}: {text}");
        assert!(text.contains("Nothing has been written yet."), "{text}");
        assert!(
            text.contains(&format!(
                "UNTRUSTED_ADAPTER: the install trust review failed ({check})."
            )),
            "{vendor}: {text}"
        );
        for needle in needles {
            assert!(text.contains(needle), "{vendor}: {needle:?} in {text}");
        }
        assert!(text.contains("Nothing was written."), "{text}");
        assert!(!text.contains("Installed the ARC hook"), "{text}");
        assert_eq!(snapshot(&daemon.home), before, "{vendor} wrote bytes");
        let rows = installations(daemon);
        assert_eq!(rows.len(), recorded + 1, "{vendor}");
        let row = &rows[recorded];
        assert_eq!(row["vendor"], vendor_id);
        assert_eq!(row["outcome"], "refused");
        assert_eq!(row["failed_check"], check);
        assert_eq!(row["binary_sha256"], serde_json::Value::Null);
    }
}

/// R-016 item 2: a group-writable arcctl (mode 0775) is refused for each
/// vendor before any write, with the mode and the `chmod g-w` fix named.
#[test]
fn r_016_trust_review_group_writable_binary_is_refused() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    let binary = copy_with_mode(&daemon, 0o775);
    let canonical = fs::canonicalize(&binary).unwrap();
    let fix = format!("Fix: run chmod g-w '{}'", canonical.display());
    assert_refused(
        &daemon,
        &binary,
        "binary_writable",
        &["mode 0775, writable by other users", &fix],
    );
    assert!(installations(&daemon)
        .iter()
        .all(|row| row["binary_path"] == binary.to_str().unwrap()));
}

/// R-016 item 2: a world-writable arcctl (mode 0757) is refused, naming
/// `chmod o-w`.
#[test]
fn r_016_trust_review_world_writable_binary_is_refused() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    let binary = copy_with_mode(&daemon, 0o757);
    assert_refused(
        &daemon,
        &binary,
        "binary_writable",
        &["mode 0757", "Fix: run chmod o-w "],
    );
}

/// R-016 item 2: a settings path that is a symlink leaving HOME is refused
/// (SRS §13.4 Path Validation); neither HOME nor the symlink's target
/// changes by a byte.
#[test]
fn r_016_trust_review_settings_symlink_escape_is_refused() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    let outside = daemon.fixture.root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    for (_, _, settings) in VENDORS {
        let link = daemon.home.join(settings);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        let target = outside.join(settings.replace('/', "-"));
        fs::write(&target, b"{}").unwrap();
        symlink(&target, &link).unwrap();
    }
    let elsewhere = snapshot(&outside);
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_arcctl"));
    let base = fs::canonicalize(&daemon.home).unwrap();
    let fix = format!(
        "Fix: replace the symlink with a regular file inside {}",
        base.display()
    );
    assert_refused(
        &daemon,
        &binary,
        "settings_symlink_escape",
        &[", outside ", &fix],
    );
    assert_eq!(snapshot(&outside), elsewhere);
}

fn sha256(path: &Path) -> String {
    Sha256::digest(fs::read(path).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// R-016 item 2: a passed review prints the canonical arcctl path and its
/// SHA-256 in the notice, registers the same path as today (D7) and is
/// recorded as `passed` with that digest. `--dry-run` prints the same
/// review and records nothing.
#[test]
fn r_016_trust_review_passed_prints_the_digest_and_is_recorded() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    let binary = PathBuf::from(env!("CARGO_BIN_EXE_arcctl"));
    let canonical = fs::canonicalize(&binary).unwrap();
    let digest = sha256(&canonical);
    let review = format!(
        "Trust review: passed.\n  arcctl: {} (canonical {}, owned by you or root, not writable by others)\n  SHA-256: {digest}\n",
        binary.display(),
        canonical.display()
    );
    for (vendor, vendor_id, settings) in VENDORS {
        let before = snapshot(&daemon.home);
        let dry = install(&daemon, &binary, vendor, &["--dry-run"]);
        let text = stderr(&dry);
        assert!(dry.status.success(), "{text}");
        assert!(text.contains(&review), "{text}");
        assert!(text.ends_with("Dry run: nothing was written.\n"), "{text}");
        assert_eq!(snapshot(&daemon.home), before);
        let recorded = installations(&daemon).len();

        let output = install(&daemon, &binary, vendor, &[]);
        let text = stderr(&output);
        assert!(output.status.success(), "{vendor}: {text}");
        let notice = text.find("Undo: arcctl hooks uninstall").unwrap();
        let shown = text.find(&review).expect("review in the notice");
        assert!(notice < shown, "{text}");
        assert!(text.contains("Trust review recorded by the ARC daemon.\n"));
        let written = fs::read_to_string(daemon.home.join(settings)).unwrap();
        assert!(
            written.contains(&format!("'{}' hooks run {vendor}", binary.display())),
            "{written}"
        );
        let rows = installations(&daemon);
        assert_eq!(rows.len(), recorded + 1, "{vendor}");
        let row = &rows[recorded];
        let resolved = fs::canonicalize(daemon.home.join(settings)).unwrap();
        assert_eq!(row["vendor"], vendor_id);
        assert_eq!(row["scope"], "user");
        assert_eq!(row["outcome"], "passed");
        assert_eq!(row["failed_check"], serde_json::Value::Null);
        assert_eq!(row["binary_path"], binary.to_str().unwrap());
        assert_eq!(row["binary_canonical_path"], canonical.to_str().unwrap());
        assert_eq!(row["binary_sha256"], digest.as_str());
        assert_eq!(row["settings_path"], resolved.to_str().unwrap());
    }
}

/// Contract D6: with no daemon listening, a passed review still installs
/// and the notice says the review was not recorded.
#[test]
fn r_016_trust_review_unreachable_daemon_installs_and_says_not_recorded() {
    let root = PathBuf::from("/tmp").join(format!(
        "arc-trust-unreachable-{}",
        arc_core::process_identity::random_job_id().unwrap()
    ));
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    for (vendor, _, settings) in VENDORS {
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .args(["hooks", "install", vendor, "--scope", "user"])
            .env_clear()
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .env(arc_core::ARC_SOCKET_PATH, root.join("absent.sock"))
            .env(arc_core::ARC_DB_PATH, root.join("absent.sqlite3"))
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        let output = super::child_watchdog::output(&mut command, "arcctl hooks install").unwrap();
        let text = stderr(&output);
        assert!(output.status.success(), "{vendor}: {text}");
        assert!(text.contains("Trust review: passed.\n"), "{text}");
        assert!(
            text.contains("Trust review not recorded: daemon unreachable.\n"),
            "{text}"
        );
        assert!(text.ends_with("Check: arcctl plugins health\n"), "{text}");
        assert!(home.join(settings).is_file());
    }
    assert!(!root.join("absent.sqlite3").exists());
    fs::remove_dir_all(root).unwrap();
}
