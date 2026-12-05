//! The Rust-generated catalogue cases every Lane B view test reads:
//! `crates/arc-daemon/tests/plugins_descriptors/catalogue-cases.json`.
//! Each report is the real descriptors and `downgrade::resolve` over
//! fabricated detections (Lane A's detection is not involved). The daemon
//! and CLI targets compare the served record with `not_discovered`; the
//! desktop's `plugins-cases.ts` and `contracts.test.ts` decode and render
//! all three. Regenerate:
//! `ARC_PLUGINS_CASES_EXPORT=1 cargo test -p arc-daemon --bin arc-daemon connection::plugins_dispatch::assembly::descriptors::cases::regenerate -- --exact`
use super::super::downgrade;
use super::descriptor;
use arc_ipc::plugins::{
    Detection, PluginCatalogueReport, Scope, UnavailableReason, VendorId, VendorRecord,
    SCHEMA_VERSION,
};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

fn record(vendor: VendorId, detections: Vec<Detection>) -> VendorRecord {
    let descriptor = descriptor(vendor);
    // Fabricated cases fix `enabled` once, so the switch never changes them.
    let resolution = downgrade::resolve(&descriptor, &detections, downgrade::unobserved());
    VendorRecord {
        descriptor,
        detections,
        mode: resolution.mode,
        mode_reason: resolution.mode_reason,
        enabled: resolution.enabled,
        connected: resolution.connected,
        local_hook_supported: resolution.local_hook_supported,
        policy_coverage: resolution.policy_coverage,
    }
}

fn installed(scope: Scope, version: &str, location: &str) -> Detection {
    Detection::Installed {
        scope,
        version: version.into(),
        location: location.into(),
    }
}

fn report(detections: impl Fn(VendorId) -> Vec<Detection>) -> PluginCatalogueReport {
    let report = PluginCatalogueReport {
        schema_version: SCHEMA_VERSION,
        vendors: VendorId::ALL
            .iter()
            .map(|vendor| record(*vendor, detections(*vendor)))
            .collect(),
    };
    assert!(report.is_valid());
    report
}

/// Every AT-PLG-04 view case: out-of-range adapters, installed Kiro and
/// Command Code, each detection-unavailable reason, a project install and
/// a vendor that is not discovered.
fn discovered(vendor: VendorId) -> Vec<Detection> {
    use Scope::*;
    let unavailable = |scope, reason| Detection::Unavailable { scope, reason };
    match vendor {
        VendorId::ClaudeCode => vec![
            Detection::NotInstalled { scope: Global },
            installed(
                User,
                "3.0.0 (Claude Code)",
                "/fixture/home/.local/bin/claude",
            ),
            unavailable(Project, UnavailableReason::ProjectScopeNotRequested),
        ],
        VendorId::Codex => vec![installed(User, "0.5.0", "/fixture/home/.local/bin/codex")],
        VendorId::Cursor => vec![installed(Global, "2025.1.1", "/fixture/bin/agent")],
        VendorId::Antigravity => vec![unavailable(User, UnavailableReason::Timeout)],
        VendorId::GrokBuild => vec![unavailable(Global, UnavailableReason::VersionQueryFailed)],
        VendorId::Kiro => vec![installed(
            User,
            "1.0.0",
            "/fixture/home/.local/bin/kiro-cli",
        )],
        VendorId::QwenCode => vec![unavailable(User, UnavailableReason::UnreadableManifest)],
        VendorId::DeepseekHarness => vec![],
        VendorId::Pi => vec![
            Detection::NotInstalled { scope: User },
            installed(Project, "0.9.0", "/fixture/project/.pi/settings.json"),
        ],
        VendorId::CommandCode => vec![installed(User, "2.0.0", "/fixture/home/.local/bin/cmd")],
        VendorId::Opencode => vec![
            Detection::NotInstalled { scope: Global },
            Detection::NotInstalled { scope: User },
            unavailable(Project, UnavailableReason::ProjectScopeNotRequested),
        ],
    }
}

/// The recorded host versions: the only records that resolve to Rewrite.
fn in_range(vendor: VendorId) -> Vec<Detection> {
    match vendor {
        VendorId::ClaudeCode => vec![installed(
            Scope::User,
            "2.1.327 (Claude Code)",
            "/fixture/home/.local/bin/claude",
        )],
        VendorId::Cursor => vec![installed(
            Scope::Global,
            "2026.11.13-eacade1",
            "/fixture/bin/agent",
        )],
        VendorId::Codex => vec![installed(
            Scope::User,
            "0.5.0",
            "/fixture/home/.local/bin/codex",
        )],
        _ => vec![],
    }
}

pub(crate) fn not_discovered() -> PluginCatalogueReport {
    report(|_| vec![])
}

fn values() -> Value {
    json!({
        "generatedFrom": "Rust arc-daemon plugins::descriptors and downgrade::resolve over fabricated detections",
        "cases": {
            "not_discovered": not_discovered(),
            "discovered": report(discovered),
            "in_range": report(in_range),
        }
    })
}

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/plugins_descriptors/catalogue-cases.json")
}

fn expected() -> String {
    serde_json::to_string_pretty(&values()).unwrap() + "\n"
}

#[test]
fn catalogue_cases_are_current_without_writing() {
    assert_eq!(fs::read_to_string(path()).unwrap(), expected());
}

#[test]
fn regenerate() {
    if std::env::var_os("ARC_PLUGINS_CASES_EXPORT").as_deref() == Some(std::ffi::OsStr::new("1")) {
        fs::write(path(), expected()).unwrap();
    }
    assert_eq!(fs::read_to_string(path()).unwrap(), expected());
}

/// The cases exercise each mode and reason the views must render.
#[test]
fn cases_cover_each_downgrade_reason_and_the_only_rewrite_records() {
    use arc_ipc::plugins::CoverageMode::*;
    let modes = |r: PluginCatalogueReport| {
        r.vendors
            .into_iter()
            .map(|v| (v.mode, v.mode_reason))
            .collect::<Vec<_>>()
    };
    let found = modes(report(discovered));
    assert_eq!(
        found[..3],
        [
            (
                Observe,
                "version 3.0.0 is outside tested range 2.1.327".into()
            ),
            (
                Observe,
                "version 0.5.0 is outside tested range (none tested)".into()
            ),
            (
                Observe,
                "version 2025.1.1 is outside tested range 2026.11.13".into()
            ),
        ]
    );
    // Past the three adapters whose reasons are fixed above, a vendor
    // without an adapter is Observe with the no-adapter reason; one that
    // has gained an adapter owns its own fixtures, and is never Managed.
    for (vendor, (mode, reason)) in VendorId::ALL.iter().zip(&found).skip(3) {
        if descriptor(*vendor).adapter_version.is_none() {
            assert_eq!((*mode, reason.as_str()), (Observe, downgrade::NO_ADAPTER));
        } else {
            assert_ne!(*mode, Managed, "{vendor:?}");
        }
    }
    let tested = modes(report(in_range));
    assert_eq!(tested[0].0, Rewrite);
    assert_eq!(tested[1].0, Observe);
    assert_eq!(tested[2].0, Rewrite);
    assert!(modes(not_discovered()).iter().all(|(m, _)| *m == Observe));
}
