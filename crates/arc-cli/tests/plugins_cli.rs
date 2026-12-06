//! Lane B target (VND-004, AT-PLG-04): `arcctl plugins list` against a real
//! resident daemon. Every process gets a cleared environment, the fixture's
//! temporary HOME and an explicit PATH; the fixture directory is removed on
//! drop. Cases and stubs live under `plugins_cli/`.
#![cfg(unix)]
#[path = "plugins_cli/cases.rs"]
mod cases;
#[path = "plugins_cli/catalogue_info_cli.rs"]
mod catalogue_info_cli;
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/mod.rs"]
mod coordination;
#[path = "plugins_cli/health.rs"]
mod health;
#[path = "plugins_cli/health_switch.rs"]
mod health_switch;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[allow(dead_code)]
#[path = "../../arc-daemon/tests/support/native_fixture.rs"]
mod native;
#[path = "plugins_cli/override_warning.rs"]
mod override_warning;
#[path = "fixtures/plugins_daemon.rs"]
mod plugins_daemon;
#[path = "plugins_cli/resolution.rs"]
mod resolution;
#[path = "plugins_cli/switch_vendors.rs"]
mod switch_vendors;

use arc_ipc::plugins::{decode_report, CoverageMode, VendorId};
use cases::*;

/// DEC-003 seam: `--json` prints the daemon's catalogue record, one record
/// per vendor in the fixed order, and it validates as the wire contract.
#[test]
fn seam_plugins_list_json_returns_the_eleven_vendor_ids_in_order() {
    let _serial = coordination::serial();
    let mut daemon = plugins_daemon::Daemon::start();
    let cwd = daemon.fixture.root.join("project");
    std::fs::create_dir_all(&cwd).unwrap();
    let mut command = daemon.arcctl(&cwd);
    command.args(["plugins", "list", "--json"]);
    let output = daemon.output(&mut command, "arcctl plugins list --json");
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let report = decode_report(&value).expect("valid catalogue record");
    let ids: Vec<_> = report.vendors.iter().map(|v| v.vendor_id()).collect();
    assert_eq!(ids, VendorId::ALL);
    let wire: Vec<_> = value["vendors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["descriptor"]["vendor_id"].as_str().unwrap())
        .collect();
    assert_eq!(
        wire,
        [
            "claude-code",
            "codex",
            "cursor",
            "antigravity",
            "grok-build",
            "kiro",
            "qwen-code",
            "deepseek-harness",
            "pi",
            "command-code",
            "opencode"
        ]
    );
    daemon.stop();
}

/// AT-PLG-04 items 1-4 and 6 on the CLI: with Claude Code and Cursor
/// installed outside their tested ranges, Codex (no tested range) installed
/// under HOME, and Kiro and Command Code installed, every vendor's mode and
/// reason in `--json` and in the human output is the one the contract gives
/// its served descriptor and detections (`resolution::expected`): Observe
/// with the no-adapter reason where the descriptor declares no adapter,
/// Observe quoting the installed version and tested range where it is
/// outside them. No Observe vendor's human section names Rewrite or Managed,
/// and Kiro, Command Code and DeepSeek Harness are never Rewrite or Managed.
#[test]
fn at_plg_04_every_downgraded_vendor_is_observe_on_the_cli_and_never_rewrite_or_managed() {
    let _serial = coordination::serial();
    let mut daemon = start();
    install_fixtures(&daemon);
    let cwd = daemon.fixture.root.join("project");
    let (_, report) = report(&daemon, &cwd);
    let human = String::from_utf8(list(&daemon, &cwd, false)).unwrap();
    assert!(human.starts_with(
        "Detection reads documented install locations; it never changes vendor settings.\n"
    ));
    assert_eq!(report.vendors.len(), VendorId::ALL.len());
    for record in &report.vendors {
        assert_fixture_detected(record);
        resolution::assert_served_resolution(record);
        let (mode, expected) = resolution::expected(record);
        if mode == CoverageMode::Observe {
            assert_observe(record, &expected);
        }
        if adapterless(record) {
            assert_observe(record, NO_ADAPTER);
        }
        // An installed fixture of a vendor that has an adapter and is
        // downgraded quotes that version and its own tested range.
        let fixture = INSTALLED.iter().find(|(id, _)| *id == record.vendor_id());
        if let (Some((_, version)), false, CoverageMode::Observe) =
            (fixture, adapterless(record), mode)
        {
            assert!(
                record
                    .mode_reason
                    .starts_with(&format!("version {version} is outside tested range ")),
                "{:?}: {}",
                record.vendor_id(),
                record.mode_reason
            );
        }
        let text = section(&human, record);
        let label = resolution::mode_label(mode);
        assert!(
            text.contains(&format!("    Coverage: {label} · {expected}")),
            "{text}"
        );
        if mode == CoverageMode::Observe {
            assert_downgraded(&text);
        }
        // Enabled is the per-vendor switch; the switch targets assert it.
        for label in [
            "Connected",
            "Local hook supported",
            "Marketplace link",
            "Policy coverage",
        ] {
            assert!(
                text.contains(&format!("    {label}: {UNAVAILABLE}")),
                "{label}\n{text}"
            );
        }
        let adapter = record
            .descriptor
            .adapter_version
            .clone()
            .unwrap_or_else(|| UNAVAILABLE.to_owned());
        assert!(
            text.contains(&format!("    Adapter version: {adapter}")),
            "{text}"
        );
    }
    // The declaration is the Rust catalogue's: identical descriptors and,
    // for vendors without an adapter, identical resolutions.
    let golden = golden("not_discovered");
    for (served, expected) in report.vendors.iter().zip(&golden.vendors) {
        // Catalogue information (VND-011) is asserted by `catalogue_info_cli`.
        let mut served = served.clone();
        served.descriptor.info = None;
        // Phase 5 install routes travel with `info` (`release_integrity`).
        served.descriptor.install_routes.clear();
        assert_eq!(served.descriptor, expected.descriptor);
        if adapterless(&served) {
            served.detections.clear();
            served.enabled = expected.enabled.clone();
            assert_eq!(&served, expected);
        }
    }
    daemon.stop();
}

/// DEC-003 and VND-004 item 7: with nothing installed, `--json` is exactly
/// the Rust catalogue (`not_discovered`, detections aside), and the desktop
/// bridge's request form to the same daemon returns the same record except
/// that project scope is `project_scope_not_requested` there.
#[test]
fn cli_json_is_the_rust_catalogue_and_matches_the_desktop_request_form() {
    let _serial = coordination::serial();
    let mut daemon = start();
    let cwd = daemon.fixture.root.join("project");
    let (cli, report) = report(&daemon, &cwd);
    assert_eq!(without_detections(report.clone()), golden("not_discovered"));
    assert!(report
        .vendors
        .iter()
        .all(|v| v.mode == CoverageMode::Observe));
    let desktop = desktop_form(&daemon);
    assert_eq!(
        without_info(without_project(cli.clone())),
        without_project(desktop.clone())
    );
    for entry in project_scope(&desktop) {
        assert_eq!(
            entry,
            serde_json::json!({"state":"unavailable","scope":"project",
                "reason":"project_scope_not_requested"})
        );
    }
    for entry in project_scope(&cli) {
        assert_ne!(entry["reason"], "project_scope_not_requested");
    }
    let human = String::from_utf8(list(&daemon, &cwd, false)).unwrap();
    assert!(human.contains("\nDiscovered (0)\n  None\n"), "{human}");
    assert!(human.contains("\nNot discovered (11)\n"), "{human}");
    for record in &report.vendors {
        assert_downgraded(&section(&human, record));
    }
    daemon.stop();
}
