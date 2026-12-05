//! Lane C target (R-016 items 2 and 3): the install trust review with its
//! `adapter_installations` record, and the operations capability over the
//! declared client identity. Built `arcctl` and a real daemon run with a
//! cleared environment, a temporary HOME, an explicit PATH and explicit
//! socket and database paths; the fixture is removed on drop.
//!
//! An adapter or hook-exec process never sends a destructive operation, so
//! the refusal cases use a raw same-user client on the real daemon's socket
//! that declares the role exactly as the shared connect path does; the
//! `identity_bytes` cases show that built `arcctl hooks run` and
//! `hook-exec` declare that role, and only to an advertising daemon.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;

#[path = "plugin_trust/identity_bytes.rs"]
mod identity_bytes;
#[path = "plugin_trust/operations.rs"]
mod operations;
#[path = "plugin_trust/review.rs"]
mod review;

use arc_ipc::{
    client::identity,
    plugins::{decode_report, Observation, VendorId},
    Request, Response,
};
use plugins_daemon::Daemon;
use serde_json::{json, Value};
use std::{os::unix::net::UnixStream, path::Path, process::Command};

fn cursor_enabled(daemon: &Daemon) -> Observation<bool> {
    let mut command = daemon.arcctl(&daemon.home);
    command.args(["plugins", "list", "--json"]);
    let output = daemon.output(&mut command, "arcctl plugins list --json");
    assert!(output.status.success(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let report = decode_report(&value).unwrap();
    report
        .vendors
        .into_iter()
        .find(|record| record.vendor_id() == VendorId::Cursor)
        .unwrap()
        .enabled
}

fn switch(daemon: &Daemon, action: &str) {
    let mut command = daemon.arcctl(&daemon.home);
    command.args(["plugins", action, "cursor"]);
    let output = daemon.output(&mut command, "arcctl plugins switch");
    assert!(output.status.success(), "{action}: {output:?}");
}

/// Contract D5: the built CLI, which declares no role, keeps its trusted
/// protocol-1 behaviour for a destructive operation: `plugins disable` and
/// `enable` change the Cursor switch on a real daemon.
#[test]
fn seam_undeclared_cli_changes_the_cursor_switch() {
    let _serial = coordination::serial();
    let daemon = Daemon::start();
    switch(&daemon, "disable");
    assert_eq!(
        cursor_enabled(&daemon),
        Observation::Observed { value: false }
    );
    switch(&daemon, "enable");
    assert_eq!(
        cursor_enabled(&daemon),
        Observation::Observed { value: true }
    );
}

/// One same-user connection to the real daemon's socket.
pub struct Peer {
    stream: UnixStream,
    next: u32,
}

impl Peer {
    pub fn connect(socket: &Path) -> Self {
        let stream = UnixStream::connect(socket).unwrap();
        stream
            .set_read_timeout(Some(child_watchdog::WATCHDOG))
            .unwrap();
        stream
            .set_write_timeout(Some(child_watchdog::WATCHDOG))
            .unwrap();
        Self { stream, next: 0 }
    }

    /// A connection that declared `role` once, as the connect path does.
    pub fn declared(socket: &Path, role: &Value) -> Self {
        let mut peer = Self::connect(socket);
        let response = peer.call(identity::OPERATION_DECLARE, json!({ "role": role }));
        assert!(response.error.is_none(), "declare {role}: {response:?}");
        assert_eq!(response.result.unwrap(), json!({ "role": role }));
        peer
    }

    pub fn call(&mut self, operation: &str, payload: Value) -> Response {
        self.next += 1;
        let mut request = Request::new(format!("plugin-trust-{}", self.next), operation);
        request.payload = payload;
        let response = arc_ipc::exchange(&mut self.stream, &request).unwrap();
        assert_eq!(response.request_id, request.request_id);
        response
    }
}

/// Rows of a read-only query on the daemon's database.
pub fn rows(database: &Path, sql: &str) -> Vec<Value> {
    let mut command = Command::new("/usr/bin/sqlite3");
    command
        .env_clear()
        .args(["-readonly", "-json"])
        .arg(database)
        .arg(sql);
    let output = child_watchdog::output(&mut command, "sqlite3").unwrap();
    assert!(output.status.success(), "{output:?}");
    if output.stdout.is_empty() {
        Vec::new()
    } else {
        serde_json::from_slice(&output.stdout).unwrap()
    }
}
