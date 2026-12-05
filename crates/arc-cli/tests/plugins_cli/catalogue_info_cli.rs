//! Lane C cases (VND-011 item 1): built `arcctl plugins list` against a real
//! resident daemon that holds `plugins.catalogue.info.v1`.
use crate::{cases, coordination};
use arc_ipc::plugins::{decode_report, CallToActionKind, PluginCatalogueReport, VendorId};

/// The Rust info cases (`catalogue-info-cases.json`) the daemon and the
/// desktop view tests read too.
fn info_cases() -> PluginCatalogueReport {
    let text =
        include_str!("../../../arc-daemon/tests/plugins_descriptors/catalogue-info-cases.json");
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    decode_report(&value["cases"]["not_discovered"]).expect("valid info case")
}

/// `--json` carries, for all 11 vendors, the name, summary, vendor OS,
/// ARC-tested OS, permission description and call to action exactly as the
/// Rust catalogue declares them; the three adapters name ARC's exact
/// install command and the eight others no command. The human output shows
/// the same strings in each vendor section.
#[test]
fn plugins_list_json_and_text_show_catalogue_info_for_all_eleven_vendors() {
    let _serial = coordination::serial();
    let mut daemon = cases::start();
    let cwd = daemon.fixture.root.join("project");
    let (_, report) = cases::report(&daemon, &cwd);
    let expected = info_cases();
    let human = String::from_utf8(cases::list(&daemon, &cwd, false)).unwrap();
    assert_eq!(report.vendors.len(), 11);
    for (served, golden) in report.vendors.iter().zip(&expected.vendors) {
        let d = &served.descriptor;
        assert_eq!(d.display_name, d.vendor_id.display_name());
        let info = d.info.as_ref().expect("catalogue info served to the CLI");
        assert_eq!(
            Some(info),
            golden.descriptor.info.as_ref(),
            "{:?}",
            d.vendor_id
        );
        let section = cases::section(&human, served);
        for line in [
            format!("    Summary: {}", info.summary),
            format!("    Permissions: {}", info.permission_description),
            format!("    Next step: {}", info.call_to_action.text),
        ] {
            assert!(section.contains(&line), "{line}\n{section}");
        }
        let all = serde_json::to_string(info).unwrap().to_ascii_lowercase();
        assert!(!all.contains("support"), "{all}");
        // The three existing hook adapters keep their exact install command;
        // which other vendors have an adapter is read from the descriptor.
        let spelling = match d.vendor_id {
            VendorId::ClaudeCode => Some("claude"),
            VendorId::Codex => Some("codex"),
            VendorId::Cursor => Some("cursor"),
            _ => None,
        };
        assert_eq!(
            info.call_to_action.kind == CallToActionKind::InstallCommand,
            d.adapter_version.is_some(),
            "{:?}",
            d.vendor_id
        );
        if let Some(spelling) = spelling {
            assert_eq!(
                info.call_to_action.text,
                format!("arcctl hooks install {spelling} --scope user")
            );
            assert!(section.contains("    ARC tested on: macOS\n"), "{section}");
        } else if d.adapter_version.is_none() {
            assert_eq!(info.call_to_action.kind, CallToActionKind::NoAdapter);
            assert!(!all.contains("arcctl"), "{all}");
            assert!(info.arc_tested_os.is_empty());
            assert!(
                section.contains("    ARC tested on: Not tested by ARC\n"),
                "{section}"
            );
        }
    }
    daemon.stop();
}
