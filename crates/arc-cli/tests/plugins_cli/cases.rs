//! Lane B cases (VND-004, AT-PLG-04 items 1-4 and 6; DEC-003) for built
//! `arcctl plugins list` against a real resident daemon. Vendor executables
//! are offline `/bin/sh` stubs that answer the documented version query
//! (closing.md "Vendor fact table") and record each invocation outside HOME.
use crate::{native, plugins_daemon::Daemon};
use arc_ipc::plugins::{
    decode_report, CoverageMode, Detection, PluginCatalogueReport, Scope, VendorId, VendorRecord,
};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
};

pub const NO_ADAPTER: &str = "ARC has no adapter for this vendor";
pub const UNAVAILABLE: &str = "Unavailable · not observed by ARC";

/// The Rust-generated cases the desktop view tests also read.
pub fn golden(case: &str) -> PluginCatalogueReport {
    let text = include_str!("../../../arc-daemon/tests/plugins_descriptors/catalogue-cases.json");
    let value: Value = serde_json::from_str(text).unwrap();
    decode_report(&value["cases"][case]).expect("valid golden case")
}

/// A daemon whose explicit PATH is HOME's `.local/bin`, then the fixture's
/// own `bin` (outside HOME), then the system tool directories.
pub fn start() -> Daemon {
    let fixture = native::Fixture::with_binary(crate::plugins_daemon::daemon_binary());
    let home = fixture.root.join("home");
    let user_bin = home.join(".local/bin");
    let global_bin = fixture.root.join("bin");
    fs::create_dir_all(&user_bin).unwrap();
    fs::create_dir_all(&global_bin).unwrap();
    let mut path = user_bin.into_os_string();
    path.push(":");
    path.push(global_bin.as_os_str());
    path.push(":/usr/bin:/bin");
    let mut daemon = Daemon {
        process: None,
        fixture,
        home,
        path,
    };
    let mut command = daemon.daemon_command();
    let mut process = native::OwnedChild::new(command.spawn().unwrap());
    daemon.fixture.wait_for(&mut process, "arc-daemon ready.");
    daemon.process = Some(process);
    daemon
}

/// An executable stub that prints `answer` for `--version`, exits 2 for any
/// other invocation, and appends each invocation to `invocations.log`.
fn stub(path: &Path, answer: &str, log: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        format!(
            "#!/bin/sh\necho \"$0 $*\" >> '{}'\n[ \"$1\" = --version ] || exit 2\necho '{answer}'\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Installed fixtures for every AT-PLG-04 CLI case: Claude Code and Cursor
/// outside their tested ranges (global), Codex as an npm install under HOME,
/// Kiro and Command Code under HOME with their documented user files.
pub fn install_fixtures(daemon: &Daemon) -> PathBuf {
    let root = &daemon.fixture.root;
    let home = &daemon.home;
    let log = root.join("invocations.log");
    stub(&root.join("bin/claude"), "3.0.0 (Claude Code)", &log);
    stub(&root.join("bin/agent"), "2025.1.1", &log);
    let package = home.join(".local/lib/node_modules/@openai/codex");
    stub(&package.join("bin/codex.js"), "codex-cli 0.5.0", &log);
    fs::write(
        package.join("package.json"),
        r#"{"name":"@openai/codex","version":"0.5.0","bin":{"codex":"bin/codex.js"}}"#,
    )
    .unwrap();
    symlink(
        "../lib/node_modules/@openai/codex/bin/codex.js",
        home.join(".local/bin/codex"),
    )
    .unwrap();
    stub(&home.join(".local/bin/kiro-cli"), "kiro-cli 1.0.0", &log);
    fs::create_dir_all(home.join(".kiro/hooks")).unwrap();
    fs::write(home.join(".kiro/hooks/fixture.json"), "{}").unwrap();
    stub(&home.join(".local/bin/cmd"), "2.0.0", &log);
    fs::create_dir_all(home.join(".commandcode")).unwrap();
    fs::write(home.join(".commandcode/settings.json"), "{}").unwrap();
    log
}

/// `arcctl plugins list [--json]` in `cwd`; asserts success and no stderr.
pub fn list(daemon: &Daemon, cwd: &Path, json: bool) -> Vec<u8> {
    fs::create_dir_all(cwd).unwrap();
    let mut command = daemon.arcctl(cwd);
    command.args(["plugins", "list"]);
    if json {
        command.arg("--json");
    }
    let output = daemon.output(&mut command, "arcctl plugins list");
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    output.stdout
}

pub fn report(daemon: &Daemon, cwd: &Path) -> (Value, PluginCatalogueReport) {
    let value: Value = serde_json::from_slice(&list(daemon, cwd, true)).unwrap();
    let report = decode_report(&value).expect("valid catalogue record");
    (value, report)
}

/// The desktop bridge's exact request (`project_root: null`) on a fresh
/// connection to the same daemon.
pub fn desktop_form(daemon: &Daemon) -> Value {
    let mut stream = native::connect(&daemon.fixture.socket);
    let mut request =
        arc_ipc::Request::new("plugins-desktop-form", arc_ipc::plugins::OPERATION_LIST);
    request.payload = serde_json::json!(arc_ipc::plugins::CatalogueRequest::default());
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    assert!(response.error.is_none(), "{response:?}");
    let value = response.result.expect("catalogue record");
    decode_report(&value).expect("valid catalogue record");
    value
}

/// The human section of one vendor: its heading and its indented lines.
pub fn section(human: &str, record: &VendorRecord) -> String {
    let d = &record.descriptor;
    let heading = format!("  {} ({})", d.display_name, d.vendor_id.as_str());
    let mut lines = human.lines().skip_while(|line| *line != heading);
    let first = lines.next().unwrap_or_else(|| panic!("{heading}\n{human}"));
    std::iter::once(first)
        .chain(lines.take_while(|line| line.starts_with("    ")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// AT-PLG-04 item 6: a downgraded vendor's section never names Rewrite or
/// Managed, in any letter case.
pub fn assert_downgraded(section: &str) {
    let lower = section.to_ascii_lowercase();
    assert!(
        !lower.contains("rewrite") && !lower.contains("managed"),
        "{section}"
    );
    assert!(section.contains("    Coverage: Observe · "), "{section}");
}

/// The versions `install_fixtures` installs, by vendor: Claude Code, Cursor
/// and Codex outside their tested ranges, Kiro and Command Code with their
/// documented user files. This is fixture state, not a statement about which
/// vendors have an adapter.
pub const INSTALLED: [(VendorId, &str); 5] = [
    (VendorId::ClaudeCode, "3.0.0"),
    (VendorId::Cursor, "2025.1.1"),
    (VendorId::Codex, "0.5.0"),
    (VendorId::Kiro, "1.0.0"),
    (VendorId::CommandCode, "2.0.0"),
];

/// The daemon must report an Installed detection carrying the fixture
/// version for every vendor `install_fixtures` installed; the resolution
/// oracle then quotes the version it reads from that detection.
pub fn assert_fixture_detected(record: &VendorRecord) {
    let Some((_, version)) = INSTALLED.iter().find(|(id, _)| *id == record.vendor_id()) else {
        return;
    };
    let found = record
        .detections
        .iter()
        .any(|d| matches!(d, Detection::Installed { version: v, .. } if v.contains(version)));
    assert!(
        found,
        "fixture {version} not detected: {:?}",
        record.detections
    );
}

/// Whether the served descriptor declares no ARC adapter.
pub fn adapterless(record: &VendorRecord) -> bool {
    !crate::resolution::has_adapter(record)
}

pub fn assert_observe(record: &VendorRecord, reason: &str) {
    assert_eq!(record.mode, CoverageMode::Observe, "{record:?}");
    assert_eq!(record.mode_reason, reason, "{record:?}");
}

/// The record with its project-scope detection removed: the only part the
/// CLI (cwd sent) and the desktop (no project root) may see differently.
pub fn without_project(mut value: Value) -> Value {
    for vendor in value["vendors"].as_array_mut().unwrap() {
        vendor["detections"]
            .as_array_mut()
            .unwrap()
            .retain(|d| d["scope"] != "project");
    }
    value
}

/// The record without detections, without catalogue information (VND-011,
/// asserted by `catalogue_info_cli`) and with `enabled` (the per-vendor
/// switch, `plugins.switch.v1`, asserted by the switch targets) taken from
/// the golden cases, which fix it once.
pub fn without_detections(mut report: PluginCatalogueReport) -> PluginCatalogueReport {
    let golden = golden("not_discovered");
    for (vendor, expected) in report.vendors.iter_mut().zip(&golden.vendors) {
        vendor.detections.clear();
        vendor.descriptor.info = None;
        // Phase 5 install routes travel with `info` (`release_integrity`).
        vendor.descriptor.install_routes.clear();
        vendor.enabled = expected.enabled.clone();
    }
    report
}

/// The record with each descriptor's negotiated `info` and install routes
/// removed: the CLI
/// asks for it, the desktop's default request form does not.
pub fn without_info(mut value: Value) -> Value {
    for vendor in value["vendors"].as_array_mut().unwrap() {
        let descriptor = vendor["descriptor"].as_object_mut().unwrap();
        descriptor.remove("info");
        // Phase 5 install routes travel with `info` (`release_integrity`).
        descriptor.remove("install_routes");
    }
    value
}

pub fn project_scope(value: &Value) -> Vec<Value> {
    value["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|v| v["detections"].as_array().unwrap().clone())
        .filter(|d| d["scope"] == serde_json::json!(Scope::Project))
        .collect()
}
