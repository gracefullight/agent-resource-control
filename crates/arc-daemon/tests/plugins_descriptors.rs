//! Lane B target (VND-004, AT-PLG-04): descriptors, capability declaration
//! and coverage resolution as a real resident daemon serves them through
//! `plugins.catalogue.v1.list`. The expected record is the Rust-generated
//! `plugins_descriptors/catalogue-cases.json` (`not_discovered`), which the
//! CLI and desktop view tests read too.
#[path = "plugins_descriptors/catalogue_info.rs"]
mod catalogue_info;
#[path = "support/plugins.rs"]
mod plugins;
#[allow(dead_code)] // The shared fixture also serves unrelated workloads.
#[path = "support/runtime.rs"]
mod runtime;
mod support;

use arc_ipc::plugins::{
    decode_report, CoverageMode, PluginCatalogueReport, VendorId, ADVERTISEMENT,
};
use runtime::Fixture;

/// Seam: the daemon advertises the capability beside its socket, and each
/// record names its vendor with the Rust display name at protocol 1.
#[test]
fn seam_daemon_advertises_the_catalogue_and_names_each_vendor_from_rust() {
    let _serial = support::serial();
    let fixture = Fixture::new();
    let mut daemon = fixture.spawn_isolated("");
    let advertisement = fixture.socket.parent().unwrap().join(ADVERTISEMENT);
    assert!(advertisement.is_file(), "{}", advertisement.display());
    let report = plugins::report(&fixture, None);
    for (record, id) in report.vendors.iter().zip(VendorId::ALL) {
        assert_eq!(record.descriptor.vendor_id, id);
        assert_eq!(record.descriptor.display_name, id.display_name());
        assert_eq!(record.descriptor.minimum_protocol_version, 1);
    }
    daemon.stop(libc::SIGTERM);
}

fn not_discovered() -> PluginCatalogueReport {
    let text = include_str!("plugins_descriptors/catalogue-cases.json");
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    decode_report(&value["cases"]["not_discovered"]).unwrap()
}

/// VND-004 items 1-4 and 6 and AT-PLG-04 item 3 as the daemon serves them:
/// for a request with and without a project root, the served descriptors
/// and resolutions are exactly the Rust catalogue's, detections aside. The
/// vendors without an adapter are Observe with no adapter, no range, nothing
/// above `documented` and only `unsupported` paths; no marketplace link is
/// served; no record is Rewrite or Managed with nothing installed.
#[test]
fn served_descriptors_and_resolutions_are_the_rust_catalogue() {
    let _serial = support::serial();
    let fixture = Fixture::new();
    let mut daemon = fixture.spawn_isolated("");
    let project = fixture.root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let expected = not_discovered();
    for root in [None, Some(project.to_str().unwrap())] {
        let mut served = plugins::report(&fixture, root);
        for (vendor, golden) in served.vendors.iter_mut().zip(&expected.vendors) {
            vendor.detections.clear();
            // `enabled` is the per-vendor switch (plugins.switch.v1), which
            // the switch targets assert; the golden cases fix it once.
            vendor.enabled = golden.enabled.clone();
        }
        assert_eq!(served, expected, "{root:?}");
    }
    for record in &expected.vendors {
        let d = &record.descriptor;
        assert_eq!(d.marketplace_link, None);
        assert_eq!(record.mode, CoverageMode::Observe);
        assert_ne!(record.mode, CoverageMode::Managed);
        // Which vendors have an adapter is read from the served descriptor,
        // so this holds whichever vendors have since gained one.
        if d.adapter_version.is_none() {
            assert_eq!(record.mode_reason, "ARC has no adapter for this vendor");
            assert_eq!(
                (&d.adapter_version, &d.supported_host_versions),
                (&None, &None)
            );
            assert!(d
                .capabilities
                .iter()
                .all(|c| c.status == arc_ipc::plugins::CapabilityStatus::Documented));
            assert!(d
                .event_paths
                .iter()
                .all(|e| e.enforcement == arc_ipc::plugins::Enforcement::Unsupported));
        }
    }
    daemon.stop(libc::SIGTERM);
}
