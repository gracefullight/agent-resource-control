//! Lane C cases (VND-011 item 1): `plugins.catalogue.info.v1` as a real
//! resident daemon serves it. The info case data lives in
//! `plugins_descriptors/catalogue-info-cases.json`, beside (never inside)
//! `catalogue-cases.json`.
use crate::{plugins, runtime::Fixture, support};

/// The keys of an `AdapterDescriptor` at protocol 1: the closed set the
/// existing Rust and desktop decoders accept (`deny_unknown_fields`, and
/// `exact()` in `plugins-contract.ts`).
const PROTOCOL_1_DESCRIPTOR_KEYS: [&str; 9] = [
    "adapter_version",
    "capabilities",
    "display_name",
    "event_paths",
    "marketplace_link",
    "minimum_protocol_version",
    "supported_host_versions",
    "surface",
    "vendor_id",
];

/// Seam: a request that does not negotiate catalogue information gets the
/// protocol-1 reply unchanged. Every descriptor carries exactly the
/// protocol-1 keys, and the existing decoder accepts the record.
#[test]
fn seam_default_catalogue_reply_decodes_with_the_protocol_1_decoder() {
    let _serial = support::serial();
    let fixture = Fixture::new();
    let mut daemon = fixture.spawn_isolated("");
    for root in [None, Some(fixture.root.to_str().unwrap())] {
        let response = plugins::list(&fixture, root);
        assert!(response.error.is_none(), "{response:?}");
        let value = response.result.expect("catalogue record");
        for vendor in value["vendors"].as_array().unwrap() {
            let mut keys: Vec<_> = vendor["descriptor"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            keys.sort_unstable();
            assert_eq!(keys, PROTOCOL_1_DESCRIPTOR_KEYS, "{vendor}");
        }
        arc_ipc::plugins::decode_report(&value).expect("protocol-1 decoder accepts it");
    }
    daemon.stop(libc::SIGTERM);
}

fn info_cases() -> arc_ipc::plugins::PluginCatalogueReport {
    let text = include_str!("catalogue-info-cases.json");
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    arc_ipc::plugins::decode_report(&value["cases"]["not_discovered"]).expect("valid info case")
}

/// One request that negotiates `plugins.catalogue.info.v1`.
fn list_with_info(fixture: &Fixture, project_root: Option<&str>) -> arc_ipc::Response {
    let mut stream = crate::runtime::connect(&fixture.socket);
    let mut request = arc_ipc::Request::new("plugins-info", arc_ipc::plugins::OPERATION_LIST);
    request.payload = serde_json::json!({"project_root": project_root, "catalogue_info": true});
    let response = arc_ipc::exchange(&mut stream, &request).unwrap();
    assert_eq!(response.request_id, request.request_id);
    response
}

/// VND-011 item 1 as the daemon serves it: holding the info advertisement,
/// it gives all 11 descriptors their name (`display_name`), summary, vendor
/// OS, ARC-tested OS, permission description and call to action, exactly
/// the Rust info cases. The three adapters carry ARC's exact install
/// command and macOS as ARC-tested; the eight others a no-adapter statement
/// with no command and no ARC-tested OS.
#[test]
fn served_catalogue_info_is_the_rust_info_for_all_eleven_vendors() {
    use arc_ipc::plugins::{CallToActionKind, VendorId};
    let _serial = support::serial();
    let fixture = Fixture::new();
    let mut daemon = fixture.spawn_isolated("");
    let advertisement = fixture
        .socket
        .parent()
        .unwrap()
        .join(arc_ipc::plugins::info::ADVERTISEMENT);
    assert!(advertisement.is_file(), "{}", advertisement.display());
    let expected = info_cases();
    for root in [None, Some(fixture.root.to_str().unwrap())] {
        let response = list_with_info(&fixture, root);
        assert!(response.error.is_none(), "{response:?}");
        let served = arc_ipc::plugins::decode_report(&response.result.unwrap()).unwrap();
        assert_eq!(served.vendors.len(), 11);
        for (record, golden) in served.vendors.iter().zip(&expected.vendors) {
            let d = &record.descriptor;
            assert_eq!(d.info, golden.descriptor.info, "{:?}", d.vendor_id);
            assert_eq!(d.display_name, d.vendor_id.display_name());
            let info = d.info.as_ref().expect("info served");
            for text in [
                &info.summary,
                &info.permission_description,
                &info.call_to_action.text,
            ] {
                assert!(!text.is_empty(), "{:?}", d.vendor_id);
            }
            // The three existing adapters keep ARC's exact install command;
            // which other vendors have an adapter is read from the served
            // descriptor, so this holds as vendors gain adapters.
            let existing = matches!(
                d.vendor_id,
                VendorId::ClaudeCode | VendorId::Codex | VendorId::Cursor
            );
            assert_eq!(
                info.call_to_action.kind == CallToActionKind::InstallCommand,
                d.adapter_version.is_some(),
                "{:?}",
                d.vendor_id
            );
            if existing {
                let spelling = match d.vendor_id {
                    VendorId::ClaudeCode => "claude",
                    VendorId::Codex => "codex",
                    _ => "cursor",
                };
                assert_eq!(info.call_to_action.kind, CallToActionKind::InstallCommand);
                assert_eq!(
                    info.call_to_action.text,
                    format!("arcctl hooks install {spelling} --scope user")
                );
                assert_eq!(info.arc_tested_os, [arc_ipc::plugins::OsName::Macos]);
            } else if d.adapter_version.is_none() {
                assert_eq!(info.call_to_action.kind, CallToActionKind::NoAdapter);
                let all = serde_json::to_string(info).unwrap().to_ascii_lowercase();
                assert!(!all.contains("arcctl") && !all.contains("support"), "{all}");
                assert!(info.arc_tested_os.is_empty());
            }
        }
    }
    daemon.stop(libc::SIGTERM);
}

/// A protocol-1 peer, which never sends `catalogue_info`, still receives the
/// old valid shape from a daemon that holds the info advertisement: exactly
/// the protocol-1 descriptor keys, accepted by the protocol-1 decoder, and
/// equal to the information reply with `info` and `install_routes` removed.
#[test]
fn protocol_1_peer_receives_the_old_catalogue_shape_while_info_is_advertised() {
    let _serial = support::serial();
    let fixture = Fixture::new();
    let mut daemon = fixture.spawn_isolated("");
    let advertisement = fixture
        .socket
        .parent()
        .unwrap()
        .join(arc_ipc::plugins::info::ADVERTISEMENT);
    assert!(advertisement.is_file(), "{}", advertisement.display());
    let old = plugins::list(&fixture, None)
        .result
        .expect("protocol-1 record");
    for vendor in old["vendors"].as_array().unwrap() {
        let mut keys: Vec<_> = vendor["descriptor"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, PROTOCOL_1_DESCRIPTOR_KEYS, "{vendor}");
    }
    arc_ipc::plugins::decode_report(&old).expect("protocol-1 decoder accepts it");
    let mut new = list_with_info(&fixture, None).result.expect("info record");
    for vendor in new["vendors"].as_array_mut().unwrap() {
        let removed = vendor["descriptor"].as_object_mut().unwrap().remove("info");
        assert!(removed.is_some(), "{vendor}");
        // Phase 5 (G-10): install routes travel with the negotiated info.
        let routes = vendor["descriptor"]
            .as_object_mut()
            .unwrap()
            .remove("install_routes");
        assert!(routes.is_some(), "{vendor}");
    }
    assert_eq!(new, old);
    daemon.stop(libc::SIGTERM);
}
