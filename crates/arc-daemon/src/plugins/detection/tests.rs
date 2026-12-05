//! Pure checks of the detection table and the version grammar. The
//! production path, through the daemon operation with fixture installs, is
//! `arc-daemon/tests/plugins_detection.rs`.
use super::{entries, vendors, vendors::Entry, version};
use arc_ipc::plugins::VendorId;

#[test]
fn every_vendor_names_an_executable_and_only_relative_documented_locations() {
    for vendor in VendorId::ALL {
        let spec = vendors::spec(vendor);
        assert!(!spec.executables.is_empty(), "{vendor:?}");
        for entry in entries(&spec) {
            let (Entry::File(path) | Entry::Dir(path) | Entry::Glob(path, _)) = *entry;
            assert!(
                !path.is_empty() && !path.starts_with('/'),
                "{vendor:?} {path}"
            );
            assert!(
                !path.split('/').any(|part| part == ".."),
                "{vendor:?} {path}"
            );
        }
    }
    // The fact table documents no global location for these and no project
    // location for DeepSeek Harness, so those scopes are never reported.
    for vendor in [
        VendorId::Antigravity,
        VendorId::Kiro,
        VendorId::DeepseekHarness,
        VendorId::Pi,
        VendorId::CommandCode,
    ] {
        assert!(vendors::spec(vendor).global.is_none(), "{vendor:?}");
    }
    assert!(vendors::spec(VendorId::DeepseekHarness).project.is_none());
}

#[test]
fn version_tokens_are_taken_from_documented_query_output_shapes() {
    for (output, expected) in [
        ("2.1.327 (Claude Code)\n", Some("2.1.327")),
        (
            "cursor-agent 2026.11.13-eacade1\n",
            Some("2026.11.13-eacade1"),
        ),
        ("grok v0.4.1\n", Some("0.4.1")),
        ("Kiro CLI version: 3.4.0, build abc\n", Some("3.4.0")),
        ("pi (1.2.3+local)\n", Some("1.2.3+local")),
        ("no version here\n", None),
        ("42\n", None),
        ("", None),
        ("\u{7}1.0\n", None),
    ] {
        assert_eq!(
            version::parse(output.as_bytes()).as_deref(),
            expected,
            "{output:?}"
        );
    }
    assert_eq!(version::token(&format!("1.{}", "0".repeat(70))), None);
}
