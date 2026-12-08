//! Phase 5 Lane A: `arcctl setup install|uninstall|status` (DEC-023,
//! NFR-016, R-019; SRS §7.1 L598-L609, §7.4 L628-L634). Contract:
//! `.arc-verify/phase-5-install-release/contract.md`.
//!
//! Built `arcctl` and a real `arc-daemon` in a temporary HOME with an
//! explicit launchctl stub that records argv (and refusing variants), and
//! fixture vendor configuration holding other products' hooks and
//! unrelated settings ([`rig`]). Every built binary gets a cleared
//! environment, an explicit PATH, explicit socket, database and launchctl
//! paths, and LLVM_PROFILE_FILE through the shared instrumentation helper.
//! The fixture directory is removed on drop.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "setup_lifecycle/hook_vendor.rs"]
mod hook_vendor;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "setup_lifecycle/login_items.rs"]
mod login_items;
#[path = "setup_lifecycle/manifest_install.rs"]
mod manifest_install;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/policy_daemon.rs"]
mod policy_daemon;
#[path = "setup_lifecycle/rig.rs"]
mod rig;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;
#[path = "setup_lifecycle/uninstall_consent.rs"]
mod uninstall_consent;

use policy_daemon::{eventually, Mode, PolicyDaemon};
use rig::{
    assert_notice, daemon_setup_status, domain, expected_plist, least_privilege, snapshot,
    status_section, stderr, stdout, Rig, ARGV_SECRET, CONVERSATION, CURSOR_HOOKS, LABEL,
    REFUSE_BOOTSTRAP, REFUSE_FIRST_BOOTOUT,
};
use serde_json::{json, Value};
use std::{fs, process::Stdio};

/// The built help of `args`, which must succeed.
fn help(rig: &PolicyDaemon, args: &[&str]) -> String {
    let mut all = args.to_vec();
    all.push("--help");
    let output = rig.arcctl(&all);
    assert!(output.status.success(), "{all:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Seam: the frozen `setup` and `status --json` command surface is
/// registered in the built `arcctl`, without starting a daemon.
#[test]
fn seam_built_arcctl_registers_the_setup_and_status_surface() {
    let rig = PolicyDaemon::prepare(Mode::Production);
    let top = help(&rig, &[]);
    assert!(top.contains("\n  setup "), "{top}");
    let setup = help(&rig, &["setup"]);
    for subcommand in ["install", "uninstall", "status"] {
        assert!(setup.contains(&format!("\n  {subcommand} ")), "{setup}");
    }
    let install = help(&rig, &["setup", "install"]);
    for flag in [
        "--yes",
        "--dry-run",
        "--no-login-service",
        "--manifest <FILE>",
        "--trusted-key <FILE>",
    ] {
        assert!(install.contains(flag), "{flag}: {install}");
    }
    let uninstall = help(&rig, &["setup", "uninstall"]);
    for flag in ["--yes", "--dry-run", "--keep-history"] {
        assert!(uninstall.contains(flag), "{flag}: {uninstall}");
    }
    assert!(help(&rig, &["setup", "status"]).contains("--json"));
    assert!(help(&rig, &["status"]).contains("--json"));
    assert!(help(&rig, &["daemon", "status"]).contains("--json"));
}

/// DEC-023 items 1-2 and NFR-024 item 11: the notice is printed before
/// anything is written; without a terminal and `--yes`, with a declined
/// prompt, with `--dry-run` and with a refused release the whole fixture
/// tree (HOME, database directory, launchctl log) stays byte-identical.
#[test]
fn dec_023_consent_precedes_the_first_write_and_refusals_write_nothing() {
    let _serial = coordination::serial();
    let rig = Rig::new(PolicyDaemon::prepare(Mode::Production));
    let before = snapshot(rig.root());

    let refused = rig.arcctl(&["setup", "install", "--vendor", "claude-code"]);
    assert!(!refused.status.success());
    assert_notice(&stdout(&refused));
    assert!(stdout(&refused).contains("claude-code"));
    assert!(
        stderr(&refused).starts_with("SETUP_CONFIRMATION_REQUIRED\n"),
        "{refused:?}"
    );
    assert!(stderr(&refused).contains("Nothing was written."));
    assert_eq!(snapshot(rig.root()), before, "no TTY, no --yes");

    let declined = rig.interactive("n", &["setup", "install"]);
    let text = stdout(&declined);
    assert!(!declined.status.success(), "{declined:?}");
    assert_notice(&text);
    let prompt = text.find("Proceed with install? [y/N]").expect("prompt");
    assert!(text.find("ARC setup notice.").unwrap() < prompt, "{text}");
    assert!(text.contains("SETUP_CANCELLED"), "{text}");
    assert_eq!(snapshot(rig.root()), before, "declined");

    let dry = rig.arcctl(&["setup", "install", "--dry-run", "--vendor", "claude-code"]);
    assert!(dry.status.success(), "{dry:?}");
    let text = stdout(&dry);
    assert_notice(&text);
    let plist = rig.plist().display().to_string();
    for line in [
        format!("  write {plist}\n"),
        format!("bootstrap {} {plist}\n", domain()),
        "  arcctl plugins install claude-code --scope user\n".to_owned(),
        "Dry run: nothing was written.\n".to_owned(),
    ] {
        assert!(text.contains(&line), "{line}: {text}");
    }
    assert!(text.find("ARC setup notice.").unwrap() < text.find("Plan:").unwrap());
    assert_eq!(snapshot(rig.root()), before, "dry run");

    // A release that cannot verify is refused before the notice.
    let release = rig.root().join("release");
    fs::create_dir_all(&release).unwrap();
    fs::write(release.join("arcctl"), b"changed bytes").unwrap();
    fs::write(release.join("manifest.json"), b"{\"files\":[]}\n").unwrap();
    let before_release = snapshot(rig.root());
    let manifest = release.join("manifest.json").display().to_string();
    let unverified = rig.arcctl(&["setup", "install", "--yes", "--manifest", &manifest]);
    assert!(!unverified.status.success());
    assert!(
        stderr(&unverified).starts_with("SETUP_RELEASE_REFUSED\n"),
        "{unverified:?}"
    );
    assert!(stderr(&unverified).ends_with("Nothing was written.\n"));
    assert!(!stdout(&unverified).contains("ARC setup notice."));
    assert_eq!(snapshot(rig.root()), before_release, "refused release");
    fs::remove_dir_all(&release).unwrap();

    let uninstall = rig.arcctl(&["setup", "uninstall"]);
    assert!(!uninstall.status.success());
    assert!(stdout(&uninstall).starts_with("ARC uninstall notice. Nothing has been removed yet."));
    assert!(stderr(&uninstall).contains("Nothing was removed."));
    let dry = rig.arcctl(&["setup", "uninstall", "--dry-run"]);
    assert!(dry.status.success());
    assert!(stdout(&dry).ends_with("Dry run: nothing was removed.\n"));
    assert_eq!(snapshot(rig.root()), before, "uninstall refusals");
    assert!(rig.launchctl_calls().is_empty());
}

/// NFR-016 items 1-2, DEC-023 items 4-5, 7, 10-11, §7.4 items 1-5: install
/// (full mode, one adapter, a bundle) then uninstall with
/// `--keep-history`. The plist and launchctl argv are exact; after install
/// a real daemon serves meter samples, the initial policy and the
/// owned-resource inventory; a running `arcctl exec` job survives the
/// uninstall and exits normally; every non-ARC byte in HOME is unchanged,
/// no ARC file, plist, socket, anchor or hook entry remains, the diagnostic
/// is redacted and a second uninstall is a no-op success.
#[test]
fn nfr_016_install_uninstall_round_trip_keeps_every_non_arc_byte_and_running_jobs() {
    let _serial = coordination::serial();
    let rig = Rig::new(PolicyDaemon::prepare(Mode::Production));
    rig.daemon.stub("cargo", "#!/bin/sh\nexec /bin/cat\n");
    let bundle = rig.root().join("ARC.app");
    fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    fs::write(bundle.join("Contents/Info.plist"), b"<plist/>\n").unwrap();
    fs::write(bundle.join("Contents/MacOS/arc-desktop"), b"desktop\n").unwrap();
    let home_before = snapshot(rig.home());
    let bundle_arg = bundle.display().to_string();

    let install = rig.arcctl(&[
        "setup",
        "install",
        "--yes",
        "--vendor",
        "claude-code",
        "--bundle",
        &bundle_arg,
    ]);
    assert!(install.status.success(), "{install:?}");
    let text = stdout(&install);
    assert_notice(&text);
    assert!(
        text.find("ARC setup notice.").unwrap() < text.find("Installed ARC (full mode).").unwrap()
    );
    assert!(text.contains("(schema "), "{text}");
    assert_eq!(
        fs::read_to_string(rig.plist()).unwrap(),
        expected_plist(&rig)
    );
    let plist = rig.plist().display().to_string();
    assert_eq!(
        rig.launchctl_calls(),
        [format!("bootstrap {} {plist}", domain())]
    );
    let built = std::path::Path::new(env!("CARGO_BIN_EXE_arcctl"));
    for name in ["arcctl", "arc-daemon"] {
        let source = built.with_file_name(name);
        assert_eq!(
            fs::read(rig.prefix().join(name)).unwrap(),
            fs::read(source).unwrap(),
            "{name}"
        );
    }
    assert_eq!(
        fs::read(rig.prefix().join("ARC.app/Contents/MacOS/arc-desktop")).unwrap(),
        b"desktop\n"
    );
    assert!(
        rig.daemon.database().is_file(),
        "the database is initialized"
    );
    // Other products' hooks and the user's settings survive the install.
    assert_eq!(
        fs::read(rig.home().join(".cursor/hooks.json")).unwrap(),
        CURSOR_HOOKS
    );
    let claude: Value =
        serde_json::from_slice(&fs::read(rig.home().join(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(claude["theme"], "dark");
    assert_eq!(
        claude["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
        "/opt/other-product/guard --strict"
    );
    assert_eq!(claude["enabledPlugins"]["arc@arc-local"], true);
    let full = json!({"schema_version": 1, "mode": "full", "reduced": [], "reason": null, "recovery_command": null});
    let status = rig.arcctl(&["setup", "status", "--json"]);
    let mut reported = serde_json::from_slice::<Value>(&status.stdout).unwrap();
    // Switch-catalogue contract: both login items; the daemon plist exists.
    assert_eq!(
        reported["login_items"],
        json!({"daemon": {"label": "dev.arc.daemon", "plist_installed": true},
               "desktop": {"label": "dev.arc.desktop", "plist_installed": false}})
    );
    reported.as_object_mut().unwrap().remove("login_items");
    assert_eq!(reported, full);

    // §7.1 items 8-9 on the initialized database, once the daemon's first
    // Meter hook pass returned (a snapshot exists then; `rig::start_settled`).
    let rig = Rig {
        daemon: rig::start_settled(rig.daemon),
        log: rig.log,
    };
    assert_eq!(
        daemon_setup_status(&rig),
        full,
        "the daemon serves the same state"
    );
    let meter = rig.daemon.json(&["meter", "snapshot"]);
    assert!(meter["sequence"].as_u64().unwrap() >= 1, "{meter}");
    assert!(
        meter["host"]["memory_available_bytes"]["reading"].is_object(),
        "{meter}"
    );
    let windows = rig.daemon.json(&["policy", "windows"]);
    assert_eq!(
        windows["windows"],
        json!([]),
        "the initial conservative policy: no learned window"
    );
    let inventory = rig.daemon.json(&["sweep", "inventory"]);
    assert_eq!(inventory["gc.candidates.count"], 0, "{inventory}");
    assert!(inventory["scopes"].is_array());

    // A running managed job with a secret in its argv.
    let mut job = rig.command(&["exec", "--", "cargo", "test", ARGV_SECRET]);
    job.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut job = child_watchdog::Owned::spawn(&mut job).unwrap();
    let wrapper = job.child.id();
    eventually(
        "the managed job running",
        || rig::has_child(wrapper),
        |running| *running,
    );

    let uninstall = rig.arcctl(&["setup", "uninstall", "--yes", "--keep-history"]);
    assert!(uninstall.status.success(), "{uninstall:?}");
    let text = stdout(&uninstall);
    assert!(
        text.starts_with("ARC uninstall notice. Nothing has been removed yet."),
        "{text}"
    );
    for line in [
        "Uninstalled ARC.\n",
        "  Login service: yes\n",
        "  Daemon stopped: yes\n",
        "  IPC socket: yes; instance anchor: yes\n",
        "  ARC adapter hooks: claude-code\n",
        "  Diagnostic kept: yes\n",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    let left = text
        .split("Running managed jobs left running: ")
        .nth(1)
        .unwrap();
    assert!(
        left.split('\n').next().unwrap().parse::<usize>().unwrap() >= 1,
        "{text}"
    );
    assert_eq!(
        rig.launchctl_calls(),
        [
            format!("bootstrap {} {plist}", domain()),
            format!("bootout {}/{LABEL}", domain())
        ]
    );
    for call in rig.launchctl_calls() {
        assert!(!call.contains("sudo") && !call.contains("system"), "{call}");
    }

    // The job was not signalled: it is still running, then exits normally.
    assert!(
        rig::has_child(wrapper),
        "the managed job survives uninstall"
    );
    drop(job.child.stdin.take());
    let exit = job.wait("arcctl exec cargo test").unwrap();
    assert!(exit.success(), "{exit:?}");

    // NFR-016: every non-ARC byte in HOME, including the other vendors'
    // hooks, the user's settings, the project, browser profile and
    // transcript, is identical; no ARC file, plist or package remains.
    assert_eq!(snapshot(rig.home()), home_before);
    for path in [
        rig.state(),
        rig.daemon.fixture.socket.clone(),
        arc_core::instance_anchor().unwrap(),
    ] {
        assert!(!path.exists(), "{} remains", path.display());
    }
    let database = rig
        .daemon
        .database()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    for (name, _) in snapshot(rig.root()) {
        let name = name.display().to_string();
        assert!(
            !name.starts_with(&database) && !name.starts_with(&format!(".{database}")),
            "{name} remains"
        );
        for prefix in [".meter-", ".plugins-", ".traffic-", ".client-identity-"] {
            assert!(!name.starts_with(prefix), "{name} remains");
        }
    }

    // §7.4 item 5: ARC's own record only.
    let diagnostic = fs::read_to_string(rig.root().join("uninstall-diagnostic.json")).unwrap();
    let value: Value = serde_json::from_str(&diagnostic).unwrap();
    assert_eq!(value["kind"], "arc.uninstall.diagnostic");
    assert_eq!(value["install_mode"], "full");
    assert_eq!(value["outcome"]["adapters_removed"], json!(["claude-code"]));
    for secret in [
        rig.home().to_str().unwrap(),
        rig.root().to_str().unwrap(),
        ARGV_SECRET,
        CONVERSATION,
        "cargo",
    ] {
        assert!(!diagnostic.contains(secret), "{secret} in {diagnostic}");
    }
    assert!(!diagnostic.contains('/'), "no path in {diagnostic}");

    let again = rig.arcctl(&["setup", "uninstall", "--yes"]);
    assert!(again.status.success(), "{again:?}");
    assert!(stdout(&again).contains("Nothing to remove: ARC is not installed for this account.\n"));
    assert_eq!(snapshot(rig.home()), home_before);
}

/// R-019 items 1-3 and the uninstall recovery rules: an interactive yes
/// with `--no-login-service`, then a refusing launchctl, each complete in
/// least-privilege mode reported by `setup status` and `arcctl status`; a
/// failed bootout is named and a re-run completes the uninstall without a
/// diagnostic.
#[test]
fn r_019_least_privilege_for_the_flag_and_a_refusing_launchctl_and_a_failed_bootout_rerun() {
    let _serial = coordination::serial();
    let rig = Rig::new(PolicyDaemon::prepare(Mode::Production));
    let home_before = snapshot(rig.home());

    let flag = rig.interactive("y", &["setup", "install", "--no-login-service"]);
    let text = stdout(&flag);
    assert!(flag.status.success(), "{flag:?}");
    assert!(
        text.find("No login service (--no-login-service)").unwrap()
            < text.find("Proceed with install? [y/N]").unwrap()
    );
    assert!(
        text.contains("Installed ARC (least_privilege mode)."),
        "{text}"
    );
    assert!(
        rig.launchctl_calls().is_empty(),
        "no launchctl call without a login service"
    );
    assert!(!rig.plist().exists());
    let status = rig.arcctl(&["setup", "status", "--json"]);
    let mut reported = serde_json::from_slice::<Value>(&status.stdout).unwrap();
    assert_eq!(reported["login_items"]["daemon"]["plist_installed"], false);
    reported.as_object_mut().unwrap().remove("login_items");
    assert_eq!(reported, least_privilege("flag"));
    assert_eq!(status_section(&rig), least_privilege("flag"));
    let human = stdout(&rig.arcctl(&["setup", "status"]));
    assert!(
        human.contains("Reduced: no login service: ARC starts only when you open it"),
        "{human}"
    );
    assert!(
        human.ends_with("Recover full mode: arcctl setup install --yes\n"),
        "{human}"
    );

    rig.launchctl(REFUSE_BOOTSTRAP);
    let refused = rig.arcctl(&["setup", "install", "--yes"]);
    assert!(refused.status.success(), "{refused:?}");
    let text = stdout(&refused);
    assert!(
        text.contains("least_privilege: launchctl refused to register ARC's login service."),
        "{text}"
    );
    assert!(
        text.contains("Bootstrap failed: 5: Input/output error"),
        "{text}"
    );
    assert!(
        text.contains("  Recover full mode: arcctl setup install --yes\n"),
        "{text}"
    );
    let plist = rig.plist().display().to_string();
    assert_eq!(
        rig.launchctl_calls(),
        [format!("bootstrap {} {plist}", domain())]
    );
    assert!(
        !rig.plist().exists(),
        "no dangling LaunchAgent after a refusal"
    );
    assert_eq!(status_section(&rig), least_privilege("launchctl_refused"));

    // Full mode, then a bootout that fails once.
    rig.launchctl(REFUSE_FIRST_BOOTOUT);
    let full = rig.arcctl(&["setup", "install", "--yes"]);
    assert!(full.status.success(), "{full:?}");
    assert_eq!(status_section(&rig)["mode"], "full");
    let failed = rig.arcctl(&["setup", "uninstall", "--yes"]);
    assert!(!failed.status.success());
    let message = stderr(&failed);
    assert!(message.starts_with("SETUP_BOOTOUT_FAILED\n"), "{message}");
    assert!(message.contains("Boot-out failed: 5"), "{message}");
    assert!(message
        .ends_with("SETUP_UNINSTALL_INCOMPLETE\nRe-run arcctl setup uninstall --yes to finish.\n"));
    assert!(rig.plist().exists(), "the plist is kept for the re-run");
    assert!(
        !rig.prefix().exists() && !rig.state().exists(),
        "the rest is removed"
    );
    let rerun = rig.arcctl(&["setup", "uninstall", "--yes"]);
    assert!(rerun.status.success(), "{rerun:?}");
    assert!(stdout(&rerun).contains("  Login service: yes\n"));
    assert!(stdout(&rerun).contains("  Diagnostic kept: no\n"));
    let bootout = format!("bootout {}/{LABEL}", domain());
    assert_eq!(
        rig.launchctl_calls()
            .iter()
            .filter(|c| **c == bootout)
            .count(),
        2
    );
    assert_eq!(snapshot(rig.home()), home_before);
    assert!(!rig.root().join("uninstall-diagnostic.json").exists());
    assert_eq!(status_section(&rig)["mode"], "not_installed");
}
