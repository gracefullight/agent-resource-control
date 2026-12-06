//! DEC-003 parity of the plugin catalogue (VND-001 item 29, AT-PLG-04 item
//! 5): the registered `plugins_list` Tauri command and built `arcctl plugins
//! list --json` read the same real resident daemon and return the same
//! record, apart from the project scope the desktop does not request.
//!
//! The daemon starts with a cleared environment, a temporary HOME, explicit
//! socket and database paths, `ARC_PLUGINS_SYSTEM_ROOT` set to an empty
//! fixture directory and an explicit PATH of fixture directories only, so no
//! real vendor installation or host configuration is read. Vendor
//! executables are offline `/bin/sh` stubs that record their argv outside
//! HOME.
use super::{daemon_bridge_support::binary, meter_router::Router, native, serialization};
// The AT-PLG-04 oracle the CLI cases use: it reads only a served record's
// descriptor and detections, never a list of which vendors have an adapter.
#[path = "../../../../../crates/arc-cli/tests/plugins_cli/resolution.rs"]
mod resolution;
use arc_desktop::bridge::DesktopBridge;
use arc_ipc::{plugins as wire, Request};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
};

fn forward_profile(command: &mut Command) {
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
}

fn stub(directory: &Path, records: &Path, name: &str, output: &str) {
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$0 $*\" >> '{}'\necho '{output}'\n",
        records.join(format!("{name}.log")).display()
    );
    let path = directory.join(name);
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The record without project-scope detections, which differ by design: the
/// CLI sends its working directory and the desktop sends no project root.
fn without_project_scope(mut record: Value) -> Value {
    for vendor in record["vendors"].as_array_mut().unwrap() {
        vendor["detections"]
            .as_array_mut()
            .unwrap()
            .retain(|detection| detection["scope"] != "project");
    }
    record
}

/// The record with each descriptor's negotiated `info` removed.
fn without_info(mut record: Value) -> Value {
    for vendor in record["vendors"].as_array_mut().unwrap() {
        let descriptor = vendor["descriptor"].as_object_mut().unwrap();
        descriptor.remove("info");
        // Phase 5 (G-10): install routes travel with the negotiated info.
        descriptor.remove("install_routes");
    }
    record
}

fn vendor<'a>(record: &'a Value, id: &str) -> &'a Value {
    record["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|vendor| vendor["descriptor"]["vendor_id"] == id)
        .unwrap()
}

#[test]
fn plugins_registered_bridge_and_arcctl_json_return_the_same_daemon_record() {
    let _serial = serialization::serial();
    let fixture = native::Fixture::with_binary(binary("arc-daemon"));
    let root = fixture.root.clone();
    let (home, opt, system, project, records) = (
        root.join("home"),
        root.join("opt/bin"),
        root.join("system"),
        root.join("project"),
        root.join("records"),
    );
    let user_bin = home.join(".local/bin");
    for directory in [&user_bin, &opt, &system, &project, &records] {
        fs::create_dir_all(directory).unwrap();
    }
    // Claude Code outside its tested range, and Kiro and Command Code installed.
    stub(&user_bin, &records, "claude", "3.0.0 (Claude Code)");
    stub(&user_bin, &records, "kiro-cli", "Kiro CLI version: 3.4.0");
    stub(&opt, &records, "cmd", "cmd 1.0.0");
    let path = format!("{}:{}", user_bin.display(), opt.display());

    let mut command = fixture.command();
    command.env_clear();
    fixture.configure(&mut command);
    command
        .env("HOME", &home)
        .env("TMPDIR", &root)
        .env("PATH", &path)
        .env("ARC_PLUGINS_SYSTEM_ROOT", &system);
    forward_profile(&mut command);
    let mut daemon = native::OwnedChild::new(command.spawn().unwrap());
    fixture.wait_for(&mut daemon, "arc-daemon ready.");

    // The registered desktop command, through the production bridge.
    let router = Router::new(DesktopBridge::from_socket_path(fixture.socket.clone()));
    let desktop = router.call("plugins_list", json!({})).unwrap()["data"].clone();
    assert!(wire::decode_report(&desktop).is_ok(), "{desktop}");
    // VND-011: the Plugins view's negotiated form carries catalogue info.
    let informed = router
        .call("plugins_list", json!({"catalogue_info": true}))
        .unwrap()["data"]
        .clone();
    assert!(wire::decode_report(&informed).is_ok(), "{informed}");
    assert_eq!(without_info(informed.clone()), desktop);

    // The same daemon operation read directly with the desktop's request.
    let mut request = Request::new("desktop-parity", wire::OPERATION_LIST);
    request.payload = json!(wire::CatalogueRequest::default());
    let direct = arc_ipc::exchange(&mut fixture.connect(), &request).unwrap();
    assert_eq!(direct.result.as_ref(), Some(&desktop), "{direct:?}");

    // Built arcctl in the (empty) project directory.
    let mut cli = Command::new(binary("arcctl"));
    cli.env_clear()
        .env("HOME", &home)
        .env("PATH", &path)
        .env(arc_core::ARC_SOCKET_PATH, &fixture.socket)
        .env(arc_core::ARC_DB_PATH, &fixture.database)
        .args(["plugins", "list", "--json"])
        .current_dir(&project)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    forward_profile(&mut cli);
    // The shared fixture's bounded wait (60 s diagnostic watchdog).
    let output = native::OwnedChild::new(cli.spawn().unwrap())
        .wait_with_output()
        .expect("arcctl plugins list --json watchdog");
    assert!(output.status.success(), "{output:?}");
    let cli: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(wire::decode_report(&cli).is_ok(), "{cli}");

    // Same record, except the project scope the desktop does not request;
    // the CLI and the Plugins view both negotiate the same information.
    assert_eq!(
        without_project_scope(cli.clone()),
        without_project_scope(informed.clone())
    );
    for record in cli["vendors"].as_array().unwrap() {
        assert!(
            record["descriptor"]["info"]["call_to_action"].is_object(),
            "{record}"
        );
    }
    for record in desktop["vendors"].as_array().unwrap() {
        let project = record["detections"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|detection| detection["scope"] == "project")
            .collect::<Vec<_>>();
        for detection in project {
            assert_eq!(detection["state"], "unavailable");
            assert_eq!(detection["reason"], "project_scope_not_requested");
        }
    }
    let cli_claude_project = vendor(&cli, "claude-code")["detections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|detection| detection["scope"] == "project")
        .cloned()
        .unwrap();
    assert_eq!(cli_claude_project["state"], "not_installed");

    // AT-PLG-04 on both surfaces: every vendor's mode and reason is the one
    // the contract gives its served descriptor and detections; a vendor
    // downgraded to Observe (here Claude Code at 3.0.0, and every vendor
    // whose descriptor declares no adapter) is never Rewrite or Managed, and
    // Kiro and Command Code, installed here, are never Rewrite or Managed.
    for record in [&desktop, &cli] {
        let report = wire::decode_report(record).unwrap();
        assert_eq!(report.vendors.len(), wire::VendorId::ALL.len());
        for served in &report.vendors {
            resolution::assert_served_resolution(served);
            if !resolution::has_adapter(served) {
                assert_eq!(served.mode, wire::CoverageMode::Observe);
                assert_eq!(served.mode_reason, resolution::NO_ADAPTER_REASON);
            }
        }
        let claude = vendor(record, "claude-code");
        assert_eq!(claude["mode"], "observe");
        let reason = claude["mode_reason"].as_str().unwrap();
        assert!(
            reason.contains("3.0.0") && reason.contains("outside tested range"),
            "{reason}"
        );
        for id in ["kiro", "command-code"] {
            let installed = vendor(record, id);
            assert_ne!(installed["mode"], "rewrite", "{id}");
            assert_ne!(installed["mode"], "managed", "{id}");
            assert!(
                installed["detections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|detection| detection["state"] == "installed"),
                "{id} installed fixture: {installed}"
            );
        }
    }

    // Detection ran only the documented version queries, once per read.
    for (name, reads) in [("claude", 4), ("kiro-cli", 4), ("cmd", 4)] {
        let log = fs::read_to_string(records.join(format!("{name}.log"))).unwrap();
        let lines: Vec<_> = log.lines().collect();
        assert_eq!(lines.len(), reads, "{name}: {log}");
        assert!(
            lines.iter().all(|line| line.ends_with(" --version")),
            "{name}: {log}"
        );
    }
    daemon.stop(libc::SIGTERM);
}

/// One desktop catalogue read is one daemon assembly even when it is slower
/// than a single bounded IPC attempt: Claude Code's documented version query
/// here takes 1 s (inside the daemon's 2 s query bound, past the client's
/// 600 ms per-attempt timeout), and the registered bridge still runs it once.
#[test]
fn plugins_registered_bridge_reads_a_slow_catalogue_once() {
    let _serial = serialization::serial();
    let fixture = native::Fixture::with_binary(binary("arc-daemon"));
    let root = fixture.root.clone();
    let (home, system, records) = (root.join("home"), root.join("system"), root.join("records"));
    let user_bin = home.join(".local/bin");
    for directory in [&user_bin, &system, &records] {
        fs::create_dir_all(directory).unwrap();
    }
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$0 $*\" >> '{}'\n/bin/sleep 1\necho '2.1.0 (Claude Code)'\n",
        records.join("claude.log").display()
    );
    let claude = user_bin.join("claude");
    fs::write(&claude, script).unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();

    let mut command = fixture.command();
    command.env_clear();
    fixture.configure(&mut command);
    command
        .env("HOME", &home)
        .env("TMPDIR", &root)
        .env("PATH", &user_bin)
        .env("ARC_PLUGINS_SYSTEM_ROOT", &system);
    forward_profile(&mut command);
    let mut daemon = native::OwnedChild::new(command.spawn().unwrap());
    fixture.wait_for(&mut daemon, "arc-daemon ready.");

    let router = Router::new(DesktopBridge::from_socket_path(fixture.socket.clone()));
    let desktop = router.call("plugins_list", json!({})).unwrap()["data"].clone();
    let report = wire::decode_report(&desktop).unwrap();
    assert_eq!(report.vendors.len(), wire::VendorId::ALL.len());
    let detections = vendor(&desktop, "claude-code")["detections"].clone();
    assert!(
        detections
            .as_array()
            .unwrap()
            .iter()
            .any(|detection| detection["state"] == "installed"),
        "{detections}"
    );
    let log = fs::read_to_string(records.join("claude.log")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.trim_end().ends_with(" --version"), "{log}");
    daemon.stop(libc::SIGTERM);
}
