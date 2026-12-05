//! Lane A target (VND-006): agent hooks installed for several vendors in one
//! temporary HOME route to exactly one resident daemon, and a second daemon
//! start is refused by the existing single-instance lock. Each test names
//! the VND-006 closing-list item (`docs/requirements/closing.md`) it closes.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "plugins_single_daemon/composition.rs"]
mod composition;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "plugins_single_daemon/eleven.rs"]
mod eleven;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;

use composition::VENDORS;

/// Seam: while one daemon serves, a second start for the same user is
/// refused by the existing single-instance lock, and the first keeps serving.
#[test]
fn seam_second_daemon_start_is_refused_by_the_instance_lock() {
    let _serial = coordination::serial();
    let mut daemon = plugins_daemon::Daemon::start();
    let other = native::Fixture::with_binary(plugins_daemon::daemon_binary());
    let mut second = daemon.daemon_command_for(&other);
    let output = daemon.output(&mut second, "second arc-daemon");
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("only one daemon per user"), "{stderr}");
    assert!(
        !String::from_utf8_lossy(&output.stdout).contains("ready"),
        "{output:?}"
    );
    assert!(!other.socket.exists());
    let mut status = daemon.arcctl(&daemon.fixture.root);
    status.arg("status");
    let status = daemon.output(&mut status, "arcctl status");
    assert!(status.status.success(), "{status:?}");
    daemon.stop();
}

/// VND-006 items 1 and 2: the Claude Code, Codex and Cursor hooks installed
/// by built `arcctl hooks install` in one temporary HOME each turn a recorded
/// `cargo build` event into the managed route, and each returned command runs
/// once through the one daemon: its single socket, and its job records grow
/// by one per vendor. A second daemon start for the same user is then refused
/// by the single-instance lock, and the first still holds all three jobs.
#[test]
fn vnd_006_three_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused() {
    let _serial = coordination::serial();
    let mut daemon = plugins_daemon::Daemon::start();
    let project = composition::project(&daemon.fixture.root);
    let marker = composition::cargo_stub(&daemon);
    let hooks: Vec<_> = VENDORS
        .iter()
        .map(|vendor| (*vendor, vendor.install(&daemon, &project)))
        .collect();
    let mut jobs = composition::recent_jobs(&daemon.fixture.socket);
    assert!(jobs.is_empty(), "{jobs:?}");
    for (count, (vendor, hook)) in hooks.iter().enumerate() {
        let event = vendor.event(&project);
        let reply = composition::output_with_input(
            &mut composition::shell(&daemon, &project, hook),
            &serde_json::to_vec(&event).unwrap(),
            "installed hook",
        );
        assert!(reply.status.success(), "{vendor:?}: {reply:?}");
        let reply: serde_json::Value = serde_json::from_slice(&reply.stdout).unwrap();
        let command = vendor.returned_command(&reply, &event);
        let mut run = composition::shell(&daemon, &project, &command);
        run.stdin(std::process::Stdio::null());
        let ran = daemon.output(&mut run, "returned hook command");
        assert!(ran.status.success(), "{vendor:?}: {ran:?}");
        assert_eq!(composition::starts(&marker), count + 1, "{vendor:?}");
        let now = composition::recent_jobs(&daemon.fixture.socket);
        assert_eq!(now.len(), count + 1, "{vendor:?}: {now:?}");
        assert!(jobs.iter().all(|job| now.contains(job)), "{now:?}");
        jobs = now;
    }
    assert_eq!(
        composition::sockets(&daemon.fixture.root),
        [daemon.fixture.socket.clone()]
    );

    let other = native::Fixture::with_binary(plugins_daemon::daemon_binary());
    let mut second = daemon.daemon_command_for(&other);
    let output = daemon.output(&mut second, "second arc-daemon");
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("only one daemon per user"),
        "{output:?}"
    );
    assert!(!other.socket.exists());
    let mut after = composition::recent_jobs(&daemon.fixture.socket);
    after.sort();
    jobs.sort();
    assert_eq!(after, jobs);
    daemon.stop();
}

/// AT-PLG-01 item 3 and G-03 item 1: the hooks of all 11 vendors, installed
/// by built `arcctl hooks install <vendor> --scope user` into one temporary
/// HOME, each answer a documented `cargo build` event with a managed command
/// (a rewrite, or a Guard denial naming it), and each managed command runs
/// once through the one daemon: the fixture holds a single socket, and the
/// daemon's job records grow by one per vendor. A second daemon start for
/// the same user is then refused, and the first still holds all 11 jobs.
#[test]
fn at_plg_01_g_03_eleven_installed_hooks_reach_one_daemon_and_a_second_daemon_is_refused() {
    let _serial = coordination::serial();
    let mut daemon = plugins_daemon::Daemon::start();
    let project = composition::project(&daemon.fixture.root);
    let marker = composition::cargo_stub(&daemon);
    let hooks: Vec<_> = eleven::ALL
        .iter()
        .map(|vendor| (*vendor, vendor.install(&daemon, &project)))
        .collect();
    assert_eq!(hooks.len(), arc_ipc::plugins::VendorId::ALL.len());
    let mut jobs = composition::recent_jobs(&daemon.fixture.socket);
    assert!(jobs.is_empty(), "{jobs:?}");
    for (count, (vendor, hook)) in hooks.iter().enumerate() {
        let event = vendor.event(&project);
        let reply = composition::output_with_input(
            &mut composition::shell(&daemon, &project, hook),
            &serde_json::to_vec(&event).unwrap(),
            "installed hook",
        );
        // An answer starts nothing; only the managed command does.
        assert_eq!(composition::starts(&marker), count, "{vendor:?}");
        let command = vendor.managed(&reply, &event);
        let mut run = composition::shell(&daemon, &project, &command);
        run.stdin(std::process::Stdio::null());
        let ran = daemon.output(&mut run, "managed command");
        assert!(ran.status.success(), "{vendor:?}: {ran:?}");
        assert_eq!(composition::starts(&marker), count + 1, "{vendor:?}");
        let now = composition::recent_jobs(&daemon.fixture.socket);
        assert_eq!(now.len(), count + 1, "{vendor:?}: {now:?}");
        assert!(jobs.iter().all(|job| now.contains(job)), "{now:?}");
        jobs = now;
    }
    assert_eq!(
        composition::sockets(&daemon.fixture.root),
        [daemon.fixture.socket.clone()]
    );

    let other = native::Fixture::with_binary(plugins_daemon::daemon_binary());
    let mut second = daemon.daemon_command_for(&other);
    let output = daemon.output(&mut second, "second arc-daemon");
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("only one daemon per user"),
        "{output:?}"
    );
    assert!(!other.socket.exists());
    let mut after = composition::recent_jobs(&daemon.fixture.socket);
    after.sort();
    jobs.sort();
    assert_eq!(after, jobs);
    assert_eq!(after.len(), 11);
    daemon.stop();
}
