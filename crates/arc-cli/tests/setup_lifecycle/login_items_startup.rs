//! Switch-catalogue Lane B: `startup.daemon` and `startup.desktop` (SRS
//! 15.5 L2151-L2152, §15.7 L2184; closing lists items 2-5 and S4) through
//! built `arcctl setup`, `arcctl switch` and a real `arc-daemon` whose
//! `ARC_LAUNCHCTL` is the [`Rig`]'s argv-recording stub. Never the
//! account's LaunchAgents or launchctl domain.
use crate::{
    child_watchdog, coordination,
    policy_daemon::{eventually, Mode, PolicyDaemon},
    rig::{domain, has_child, snapshot, stderr, stdout, Rig, LABEL},
};
use serde_json::{json, Value};
use std::{fs, process::Stdio};

const DESKTOP: &str = "dev.arc.desktop";

/// A rig whose daemon (once started) uses the Rig's launchctl stub.
fn rig() -> Rig {
    let prepared = PolicyDaemon::prepare(Mode::Production);
    let stub = prepared.bin.join("launchctl");
    Rig::new(prepared.with_env("ARC_LAUNCHCTL", stub))
}

fn started(rig: Rig) -> Rig {
    Rig {
        daemon: rig.daemon.start(),
        log: rig.log,
    }
}

fn desktop_plist(rig: &Rig) -> std::path::PathBuf {
    rig.home()
        .join(format!("Library/LaunchAgents/{DESKTOP}.plist"))
}

fn set(rig: &Rig, key: &str, on: bool) -> Value {
    rig.daemon
        .json(&["switch", "set", key, if on { "on" } else { "off" }])
}

fn switch(rig: &Rig, key: &str) -> Value {
    rig.daemon.json(&["switch", "get", key])
}

fn login_items(rig: &Rig) -> Value {
    let status = rig.arcctl(&["setup", "status", "--json"]);
    assert!(status.status.success(), "{status:?}");
    serde_json::from_slice::<Value>(&status.stdout).unwrap()["login_items"].clone()
}

/// `setup install --desktop-app` writes the desktop login item (and no
/// bootstrap for it); status reports both; the switches issue exactly
/// `launchctl disable|enable gui/<uid>/<label>` through the configured
/// launchctl, commit one `policy.changed` row each, and never signal the
/// running daemon or a running job; a refusal leaves value and revision
/// unchanged and returns its cause; uninstall boots out and removes it.
#[test]
fn startup_switches_drive_launchctl_disable_enable_and_refusals_roll_back() {
    let _serial = coordination::serial();
    let rig = rig();
    let app = rig.root().join("Applications/ARC.app");
    fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
    let app_arg = app.display().to_string();

    // A relative app path is refused before anything is written.
    let before = snapshot(rig.root());
    let invalid = rig.arcctl(&["setup", "install", "--yes", "--desktop-app", "ARC.app"]);
    assert!(!invalid.status.success());
    assert!(
        stderr(&invalid).starts_with("SETUP_DESKTOP_APP_INVALID\n"),
        "{invalid:?}"
    );
    assert_eq!(snapshot(rig.root()), before);
    let dry = rig.arcctl(&["setup", "install", "--dry-run", "--desktop-app", &app_arg]);
    assert!(dry.status.success(), "{dry:?}");
    let text = stdout(&dry);
    assert!(
        text.contains(&format!(
            "Open {app_arg} when you log in (user LaunchAgent {DESKTOP})."
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!("  write {}\n", desktop_plist(&rig).display())),
        "{text}"
    );
    assert_eq!(snapshot(rig.root()), before, "dry run");

    let install = rig.arcctl(&["setup", "install", "--yes", "--desktop-app", &app_arg]);
    assert!(install.status.success(), "{install:?}");
    assert!(stdout(&install).contains(&format!(
        "  Desktop login item: {} (opens at your next login)\n",
        desktop_plist(&rig).display()
    )));
    assert_eq!(
        fs::read_to_string(desktop_plist(&rig)).unwrap(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\
             \t<key>Label</key>\n\t<string>{DESKTOP}</string>\n\
             \t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/usr/bin/open</string>\n\t\t<string>{app_arg}</string>\n\t</array>\n\
             \t<key>RunAtLoad</key>\n\t<true/>\n\
             \t<key>ProcessType</key>\n\t<string>Interactive</string>\n\
             </dict>\n</plist>\n"
        )
    );
    let plist = rig.plist().display().to_string();
    // Only the daemon is bootstrapped; installing opens no window.
    assert_eq!(
        rig.launchctl_calls(),
        [format!("bootstrap {} {plist}", domain())]
    );
    assert_eq!(
        login_items(&rig),
        json!({"daemon": {"label": LABEL, "plist_installed": true},
               "desktop": {"label": DESKTOP, "plist_installed": true}})
    );
    let human = stdout(&rig.arcctl(&["setup", "status"]));
    assert!(human.starts_with("ARC setup: full\n"), "{human}");
    assert!(
        human.contains("Login item dev.arc.daemon: installed (Start Governor at Login)\n"),
        "{human}"
    );
    assert!(
        human.contains("Login item dev.arc.desktop: installed (Show ARC in Menu Bar / Tray)\n"),
        "{human}"
    );

    let mut rig = started(rig);
    rig.daemon.stub("cargo", "#!/bin/sh\nexec /bin/cat\n");
    let mut command = rig.command(&["exec", "--", "cargo", "test"]);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut job = child_watchdog::Owned::spawn(&mut command).unwrap();
    let wrapper = job.child.id();
    eventually(
        "the managed job running",
        || has_child(wrapper),
        |running| *running,
    );

    let mut calls = rig.launchctl_calls().len();
    for (key, label) in [("startup.daemon", LABEL), ("startup.desktop", DESKTOP)] {
        for (on, verb, revision) in [(false, "disable", 1), (true, "enable", 2)] {
            let reply = set(&rig, key, on);
            assert_eq!(reply["status"], "COMMITTED", "{key}: {reply}");
            assert_eq!(
                (&reply["switch"]["enabled"], &reply["switch"]["revision"]),
                (&json!(on), &json!(revision)),
                "{key}: {reply}"
            );
            let log = rig.launchctl_calls();
            assert_eq!(
                log[calls..],
                [format!("{verb} {}/{label}", domain())],
                "{key} {verb}"
            );
            calls = log.len();
        }
        assert_eq!(
            rig.daemon.policy_changes(key),
            [
                json!({"before": 1, "after": 0}),
                json!({"before": 0, "after": 1})
            ],
            "{key}"
        );
    }
    // S4: neither the daemon nor the job was signalled.
    let daemon = rig.daemon.process.as_mut().unwrap();
    assert!(
        daemon.try_wait().unwrap().is_none(),
        "the daemon keeps running"
    );
    assert!(has_child(wrapper), "the managed job keeps running");

    // §15.7 rollback: launchctl refuses `disable`.
    let log = rig.log.display().to_string();
    rig.daemon.stub(
        "launchctl",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{log}'\n\
             [ \"$1\" = disable ] && {{ echo 'Disable failed: 1: Operation not permitted' >&2; exit 1; }}\nexit 0\n"
        ),
    );
    for (key, label) in [("startup.daemon", LABEL), ("startup.desktop", DESKTOP)] {
        let reply = set(&rig, key, false);
        assert_eq!(reply["status"], "REJECTED", "{key}: {reply}");
        assert_eq!(reply["reason"], "LOGIN_ITEM_REFUSED", "{key}: {reply}");
        assert_eq!(reply["switch"]["enabled"], true, "{reply}");
        assert_eq!(reply["switch"]["revision"], 2, "{reply}");
        let read = switch(&rig, key);
        assert_eq!(
            (&read["enabled"], &read["revision"]),
            (&json!(true), &json!(2))
        );
        assert_eq!(rig.daemon.policy_changes(key).len(), 2, "no audit row");
        let log = rig.launchctl_calls();
        assert_eq!(log[calls..], [format!("disable {}/{label}", domain())]);
        // The human route names the cause.
        let human = rig.arcctl(&["switch", "set", key, "off"]);
        assert!(!human.status.success());
        assert!(
            stderr(&human).contains("SWITCH_REJECTED: LOGIN_ITEM_REFUSED: launchctl refused"),
            "{human:?}"
        );
        calls = rig.launchctl_calls().len();
    }
    drop(job.child.stdin.take());
    assert!(job.wait("arcctl exec cargo test").unwrap().success());

    // Uninstall boots the desktop item out and removes it.
    rig.launchctl("accept");
    let uninstall = rig.arcctl(&["setup", "uninstall", "--yes"]);
    assert!(uninstall.status.success(), "{uninstall:?}");
    assert!(
        stdout(&uninstall).contains("  Desktop login item: yes\n"),
        "{uninstall:?}"
    );
    assert!(rig.launchctl_calls()[calls..].contains(&format!("bootout {}/{DESKTOP}", domain())));
    assert!(!desktop_plist(&rig).exists() && !rig.plist().exists());
    assert_eq!(
        login_items(&rig),
        json!({"daemon": {"label": LABEL, "plist_installed": false},
               "desktop": {"label": DESKTOP, "plist_installed": false}})
    );
}
