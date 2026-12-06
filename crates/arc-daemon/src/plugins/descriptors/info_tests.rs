//! VND-011 item 1 over the Rust catalogue, and the generated info cases
//! (`tests/plugins_descriptors/catalogue-info-cases.json`) the daemon, CLI
//! and desktop tests read. Regenerate:
//! `ARC_PLUGINS_INFO_EXPORT=1 cargo test -p arc-daemon --bin arc-daemon connection::plugins_dispatch::assembly::descriptors::info::tests::regenerate -- --exact`
use super::super::{cases, descriptor};
use super::*;
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

const ADAPTERS: [(VendorId, &str); 3] = [
    (
        VendorId::ClaudeCode,
        "arcctl hooks install claude --scope user",
    ),
    (VendorId::Codex, "arcctl hooks install codex --scope user"),
    (VendorId::Cursor, "arcctl hooks install cursor --scope user"),
];

/// Every vendor gets information that validates against its descriptor;
/// the three adapters carry their exact runnable install command and the
/// ARC-tested macOS, and the eight others a no-adapter statement with no
/// command, no ARC-tested OS and no support claim.
#[test]
fn every_vendor_has_valid_info_and_only_adapters_name_an_install_command() {
    for vendor in VendorId::ALL {
        let info = catalogue_info(vendor).expect("info for every vendor");
        let d = descriptor(vendor);
        assert!(
            info.is_valid(d.adapter_version.is_some()),
            "{vendor:?}: {info:?}"
        );
        let text = serde_json::to_string(&info).unwrap().to_ascii_lowercase();
        assert!(!text.contains("support"), "{vendor:?}: {text}");
        // The CLI renders info inside sections that never name these grades.
        assert!(
            !text.contains("rewrite") && !text.contains("managed"),
            "{text}"
        );
        match ADAPTERS.iter().find(|(id, _)| *id == vendor) {
            Some((_, command)) => {
                assert_eq!(info.call_to_action.kind, CallToActionKind::InstallCommand);
                assert_eq!(info.call_to_action.text, *command);
                assert_eq!(info.arc_tested_os, [OsName::Macos]);
                assert!(info.vendor_os.contains(&OsName::Macos));
            }
            // A vendor outside the three existing adapters: no adapter in its
            // descriptor means a no-adapter statement; an adapter means an
            // install command (the lane that adds it owns its text).
            None if d.adapter_version.is_none() => {
                assert_eq!(info.call_to_action.kind, CallToActionKind::NoAdapter);
                assert_eq!(info.call_to_action.text, NO_ADAPTER_ACTION);
                assert!(!text.contains("arcctl"), "{text}");
                assert!(info.arc_tested_os.is_empty());
            }
            None => {
                assert_eq!(info.call_to_action.kind, CallToActionKind::InstallCommand)
            }
        }
    }
    // The pages the fact table cites: Codex names macOS and Linux only; four
    // vendors name no OS, which stays empty rather than guessed.
    let os = |v| catalogue_info(v).unwrap().vendor_os;
    assert_eq!(os(VendorId::Codex), [OsName::Macos, OsName::Linux]);
    for vendor in [
        VendorId::GrokBuild,
        VendorId::DeepseekHarness,
        VendorId::Pi,
        VendorId::CommandCode,
    ] {
        assert!(os(vendor).is_empty(), "{vendor:?}");
    }
}

/// The `not_discovered` catalogue case with each descriptor's information
/// and, served with it (Phase 5, G-10), its install routes.
pub(crate) fn info_report() -> arc_ipc::plugins::PluginCatalogueReport {
    let mut report = cases::not_discovered();
    for record in &mut report.vendors {
        record.descriptor.info = catalogue_info(record.vendor_id());
        record.descriptor.install_routes = super::super::install_routes(record.vendor_id());
    }
    assert!(report.is_valid());
    report
}

fn values() -> Value {
    json!({
        "generatedFrom": "Lane C: Rust arc-daemon plugins::descriptors::info over the cited vendor fact table; Phase 5 Lane B: plugins::descriptors::install_routes",
        "cases": { "not_discovered": info_report() },
    })
}

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/plugins_descriptors/catalogue-info-cases.json")
}

fn expected() -> String {
    serde_json::to_string_pretty(&values()).unwrap() + "\n"
}

#[test]
fn catalogue_info_cases_are_current_without_writing() {
    assert_eq!(fs::read_to_string(path()).unwrap(), expected());
}

#[test]
fn regenerate() {
    if std::env::var_os("ARC_PLUGINS_INFO_EXPORT").as_deref() == Some(std::ffi::OsStr::new("1")) {
        fs::write(path(), expected()).unwrap();
    }
    assert_eq!(fs::read_to_string(path()).unwrap(), expected());
}
