//! Lane B cases (VND-008): the permission and risk notice before any write,
//! `--dry-run`, and no system-level registration. Built `arcctl` runs with a
//! cleared environment, a temporary HOME, an explicit PATH and a fixture
//! `ARC_PLUGINS_SYSTEM_ROOT`; the fixture directory is removed on drop.
#[path = "install_consent/fixture.rs"]
mod fixture;
pub use fixture::*;

use std::{fs, path::Path};

fn running(child: &mut crate::child_watchdog::Owned) -> bool {
    child.child.try_wait().unwrap().is_none()
}

fn install_user(fixture: &Fixture, vendor: &str) {
    let output = fixture.run(&["hooks", "install", vendor, "--scope", "user"]);
    assert!(output.status.success(), "{vendor}: {output:?}");
}

const NOTICE_LINES: [&str; 6] = [
    "Files:\n",
    "Runs on each tool call: ",
    "Can see: ",
    "Can change: ",
    "Pause: arcctl plugins disable ",
    "Undo: arcctl hooks uninstall ",
];

fn assert_notice(text: &str, vendor: Vendor, root: &Path, scope: &str) {
    let mut at = 0;
    for line in NOTICE_LINES {
        let found = text[at..]
            .find(line)
            .unwrap_or_else(|| panic!("{}: missing {line:?} in order: {text}", vendor.name));
        at += found + line.len();
    }
    let mut files = vec![vendor.settings_in(root), vendor.lock_in(root)];
    files.extend(vendor.identity_in(root));
    for file in files {
        assert!(
            text.contains(&format!("  {} (", file.display())),
            "{}: notice omits {}: {text}",
            vendor.name,
            file.display()
        );
    }
    let quoted = format!("'{}'", env!("CARGO_BIN_EXE_arcctl"));
    assert!(
        text.contains(&format!(
            "Runs on each tool call: {quoted} hooks run {}",
            vendor.name
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!("Pause: arcctl plugins disable {}\n", vendor.name)),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "Undo: arcctl hooks uninstall {} --scope {scope}",
            vendor.name
        )),
        "{text}"
    );
}

/// R-016 item 2: the passed trust review after the notice's Undo line,
/// naming built arcctl's canonical path and a 64-hex SHA-256.
fn assert_trust_review(text: &str) {
    let undo = text.find("Undo: arcctl hooks uninstall ").expect("notice");
    let review = text.find("Trust review: passed.\n").expect("review");
    assert!(undo < review, "{text}");
    let canonical = fs::canonicalize(env!("CARGO_BIN_EXE_arcctl")).unwrap();
    assert!(
        text.contains(&format!("(canonical {}, ", canonical.display())),
        "{text}"
    );
    let digest = text[review..]
        .split("  SHA-256: ")
        .nth(1)
        .and_then(|rest| rest.get(..65))
        .expect("SHA-256 line");
    assert!(
        digest.ends_with('\n')
            && digest[..64]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "{text}"
    );
}

/// The PreToolUse command ARC recorded in the vendor settings.
fn installed_command(vendor: Vendor, root: &Path) -> String {
    let settings: serde_json::Value =
        serde_json::from_slice(&fs::read(vendor.settings_in(root)).unwrap()).unwrap();
    let (event, group) = if vendor.name == "cursor" {
        ("preToolUse", false)
    } else {
        ("PreToolUse", true)
    };
    settings["hooks"][event]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            if group {
                &entry["hooks"][0]["command"]
            } else {
                &entry["command"]
            }
        })
        .filter_map(serde_json::Value::as_str)
        .find(|command| command.contains(&format!(" hooks run {} ", vendor.name)))
        .unwrap()
        .to_owned()
}

/// Seam: a user-scope install of each vendor ARC installs into writes its
/// settings under the fixture HOME and nothing under the fixture system
/// root.
#[test]
fn seam_user_install_writes_nothing_under_the_fixture_system_root() {
    let fixture = Fixture::new("install-consent-seam");
    fs::write(fixture.system.join("sentinel"), b"untouched").unwrap();
    let before = snapshot(&fixture.system);
    for (vendor, settings) in [
        ("claude", ".claude/settings.json"),
        ("codex", ".codex/hooks.json"),
        ("cursor", ".cursor/hooks.json"),
    ] {
        let output = fixture.run(&["hooks", "install", vendor, "--scope", "user"]);
        assert!(output.status.success(), "{vendor}: {output:?}");
        assert!(fixture.home.join(settings).is_file(), "{vendor}");
        assert_eq!(snapshot(&fixture.system), before, "{vendor}");
    }
}

/// VND-008 item 1: built `arcctl` prints the full notice while it waits at
/// the vendor lock the test holds, and the settings file is still byte for
/// byte what it was; only after the test releases the lock does the install
/// write, print its result line and leave the other vendors untouched.
#[test]
fn vnd_008_notice_precedes_the_first_write_while_the_installer_waits_at_the_held_lock() {
    for vendor in VENDORS {
        let fixture = Fixture::new("install-consent-notice");
        for other in VENDORS.iter().filter(|other| other.name != vendor.name) {
            install_user(&fixture, other.name);
        }
        let settings = vendor.settings_in(&fixture.home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        let user = if vendor.name == "cursor" {
            &b"{\"version\":1,\"hooks\":{\"preToolUse\":[{\"command\":\"echo user\"}]}}"[..]
        } else {
            &b"{\"hooks\":{\"PreToolUse\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"echo user\"}]}]}}"[..]
        };
        fs::write(&settings, user).unwrap();
        let others = vendor.others(&fixture.home);
        let system = snapshot(&fixture.system);
        let held = Held::new(&vendor.lock_in(&fixture.home));
        let before = vendor.state(&fixture.home);
        let (mut child, log) = fixture.start(
            &["hooks", "install", vendor.name, "--scope", "user"],
            &format!("{}-notice", vendor.name),
        );
        let undo = format!(
            "Undo: arcctl hooks uninstall {} --scope user\n",
            vendor.name
        );
        let notice = await_text(&mut child, &log, &undo);
        assert_notice(&notice, vendor, &fixture.home, "user");
        // Observed while the installer is blocked at the held lock.
        assert!(running(&mut child), "{}", vendor.name);
        assert_eq!(vendor.state(&fixture.home), before, "{}", vendor.name);
        assert!(vendor.temporaries(&fixture.home).is_empty());
        drop(held);
        let status = child.wait("arcctl hooks install").unwrap();
        let text = fs::read_to_string(&log).unwrap();
        assert!(status.success(), "{}: {status}: {text}", vendor.name);
        assert!(
            text.ends_with("Check: arcctl plugins health\n"),
            "{}: {text}",
            vendor.name
        );
        assert!(text.starts_with(&notice), "{text}");
        // R-016 item 2 (contract D6): the review follows the notice, and
        // with no daemon listening the install proceeds unrecorded.
        assert_trust_review(&text);
        assert!(
            text.contains("Trust review not recorded: daemon unreachable.\n"),
            "{text}"
        );
        assert_ne!(fs::read(&settings).unwrap(), user);
        let command = installed_command(vendor, &fixture.home);
        let shown = command.split(" id=").next().unwrap();
        assert!(notice.contains(&format!("Runs on each tool call: {shown}")));
        assert_eq!(vendor.others(&fixture.home), others, "{}", vendor.name);
        assert_eq!(snapshot(&fixture.system), system);
    }
}

/// VND-008 item 1: `--dry-run` prints the same notice and writes nothing
/// anywhere in the fixture, before and after an install; once installed,
/// the notice names the exact recorded hook command.
#[test]
fn vnd_008_dry_run_prints_the_notice_and_writes_nothing() {
    for vendor in VENDORS {
        let fixture = Fixture::new("install-consent-dry-run");
        for other in VENDORS.iter().filter(|other| other.name != vendor.name) {
            install_user(&fixture, other.name);
        }
        for installed in [false, true] {
            if installed {
                install_user(&fixture, vendor.name);
            }
            let before = snapshot(&fixture.root);
            let output = fixture.run(&[
                "hooks",
                "install",
                vendor.name,
                "--scope",
                "user",
                "--dry-run",
            ]);
            let text = String::from_utf8(output.stderr).unwrap();
            assert!(output.status.success(), "{}: {text}", vendor.name);
            assert!(output.stdout.is_empty());
            assert_notice(&text, vendor, &fixture.home, "user");
            assert_trust_review(&text);
            assert!(text.ends_with("Dry run: nothing was written.\n"), "{text}");
            assert_eq!(snapshot(&fixture.root), before, "{}", vendor.name);
            if installed {
                let command = installed_command(vendor, &fixture.home);
                assert!(
                    text.contains(&format!("Runs on each tool call: {command}\n")),
                    "{text}"
                );
            }
        }
        let workspace = fixture.workspace.to_str().unwrap();
        let before = snapshot(&fixture.root);
        let output = fixture.run(&[
            "hooks",
            "install",
            vendor.name,
            "--scope",
            "workspace",
            "--workspace",
            workspace,
            "--dry-run",
        ]);
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{text}");
        assert_notice(&text, vendor, &fixture.workspace, "workspace --workspace");
        assert_eq!(snapshot(&fixture.root), before);
    }
}

/// VND-008 item 2: no install, dry run or failed install of any vendor
/// writes under the fixture system root, where the vendor fact table's
/// documented global and managed paths are rerooted; the HOME settings of a
/// failed install keep their bytes.
#[test]
fn vnd_008_no_install_dry_run_or_failed_install_writes_a_system_or_global_path() {
    let fixture = Fixture::new("install-consent-system");
    let system = snapshot(&fixture.system);
    assert_eq!(
        system.iter().filter(|(_, bytes)| !bytes.is_empty()).count(),
        GLOBAL_PATHS.len()
    );
    for vendor in VENDORS {
        let settings = vendor.settings_in(&fixture.home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, b"[ not a settings object").unwrap();
        let broken = vendor.state(&fixture.home);
        let output = fixture.run(&["hooks", "install", vendor.name, "--scope", "user"]);
        assert!(!output.status.success(), "{}: {output:?}", vendor.name);
        assert_eq!(
            vendor.state(&fixture.home)[..2],
            broken[..2],
            "{}",
            vendor.name
        );
        assert_eq!(snapshot(&fixture.system), system, "{} failed", vendor.name);
        fs::remove_file(&settings).unwrap();
        for args in [
            &[
                "hooks",
                "install",
                vendor.name,
                "--scope",
                "user",
                "--dry-run",
            ][..],
            &["hooks", "install", vendor.name, "--scope", "user"][..],
        ] {
            let output = fixture.run(args);
            assert!(output.status.success(), "{args:?}: {output:?}");
            assert_eq!(snapshot(&fixture.system), system, "{args:?}");
        }
    }
}

/// VND-008 item 2: ARC offers no system, global or managed scope. Each is
/// refused as a usage error before any notice or write.
#[test]
fn vnd_008_system_global_and_managed_scopes_are_rejected() {
    let fixture = Fixture::new("install-consent-scope");
    let before = snapshot(&fixture.root);
    for vendor in VENDORS {
        for scope in ["system", "global", "managed"] {
            for dry_run in [false, true] {
                let mut args = vec!["hooks", "install", vendor.name, "--scope", scope];
                if dry_run {
                    args.push("--dry-run");
                }
                let output = fixture.run(&args);
                let text = String::from_utf8_lossy(&output.stderr);
                assert_eq!(output.status.code(), Some(2), "{args:?}: {text}");
                assert!(text.contains("invalid value"), "{text}");
                assert!(!text.contains("Files:"), "{text}");
                assert_eq!(snapshot(&fixture.root), before, "{args:?}");
            }
        }
    }
}
