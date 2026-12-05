//! Lane A, owner merge and lease reconciliation (SWP-024, NFR-021 item 2):
//! built `arcctl` against a real resident daemon. Lane-owned target
//! (phase-3-closeout contract): the contract's seam test here, and Lane A's
//! named tests in `sweep_owner_merge/merge.rs` (SWP-024 items 1 and 2) and
//! `sweep_owner_merge/restart.rs` (NFR-021 item 2). Those run on macOS,
//! where a browser profile is proven created by its command (birth-time
//! proof; `sweep_browsers`), and use its offline browser stub
//! (`sweep_browsers/lab.rs`) through `arcctl hook-exec --arc-vendor`.
//!
//! Every process gets a cleared environment, the temporary HOME, an
//! explicit PATH holding only the fixture's stubs, and LLVM_PROFILE_FILE
//! through the shared instrumentation helper. Waits observe state under a
//! 60 s watchdog; nothing waits on time.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[cfg(target_os = "macos")]
#[path = "sweep_browsers/lab.rs"]
mod lab;
#[cfg(target_os = "macos")]
#[path = "sweep_owner_merge/merge.rs"]
mod merge;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[cfg(target_os = "macos")]
#[path = "sweep_owner_merge/restart.rs"]
mod restart;
#[cfg(target_os = "macos")]
#[path = "sweep_owner_merge/rig.rs"]
mod rig;
#[path = "fixtures/sweep_daemon.rs"]
mod sweep_daemon;

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use sweep_daemon::SweepDaemon;

/// The fixture build tool: a tracked build that creates nothing.
const CARGO: &str = "#!/bin/sh\nexit 0\n";
/// One opaque hook session digest (64 lowercase hex digits).
const SESSION: &str = "5e55105e55105e55105e55105e55105e55105e55105e55105e55105e55105e55";

/// One read-only sqlite3 value through the fixture's database.
fn value(database: &Path, sql: &str) -> String {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-readonly", "-cmd", ".timeout 10000"])
        .arg(database)
        .arg(sql)
        .stdin(Stdio::null());
    let output = child_watchdog::output(&mut command, "sqlite3 read").unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// `arcctl hook-exec --arc-vendor claude-code --arc-session <digest> --
/// cargo build` in `dir`: the installed hook's route for one vendor session.
fn hook_build(daemon: &SweepDaemon, dir: &Path) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
    command
        .env_clear()
        .env("HOME", &daemon.home)
        .env("PATH", &daemon.path)
        .env(arc_core::ARC_SOCKET_PATH, &daemon.fixture.socket)
        .env(arc_core::ARC_DB_PATH, &daemon.fixture.database)
        .current_dir(dir)
        .args(["hook-exec", "--arc-vendor", "claude-code", "--arc-session"])
        .args([SESSION, "--", "cargo", "build"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    instrumentation::forward(&mut command);
    let output = child_watchdog::output(&mut command, "arcctl hook-exec cargo build").unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// Contract seam on existing behaviour: two births that one vendor session
/// reports for the same canonical directory resolve to one
/// `resource_objects` row, which both births reference.
#[test]
fn seam_two_births_of_one_identity_from_one_vendor_share_one_resource_row() {
    let _serial = coordination::serial();
    let prepared = SweepDaemon::prepare();
    prepared.stub("cargo", CARGO);
    let daemon = prepared.start();
    let dir = daemon.home.join("project");
    fs::create_dir_all(&dir).unwrap();
    let dir = fs::canonicalize(dir).unwrap();
    let database = daemon.fixture.database.clone();
    let scope = format!(
        "FROM resource_births_gc b JOIN resource_objects r ON r.id=b.resource_id
         WHERE r.resource_type='cache_scope' AND r.canonical_path='{}'",
        dir.display()
    );

    hook_build(&daemon, &dir);
    hook_build(&daemon, &dir);
    let end = Instant::now() + Duration::from_secs(60);
    while value(&database, &format!("SELECT count(*) {scope}")) != "2" {
        assert!(Instant::now() < end, "two births: 60 s watchdog expired");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        value(&database, &format!("SELECT count(DISTINCT r.id) {scope}")),
        "1"
    );
    assert_eq!(
        value(
            &database,
            &format!(
                "SELECT count(*) FROM resource_objects WHERE canonical_path='{}'",
                dir.display()
            )
        ),
        "1"
    );
}
