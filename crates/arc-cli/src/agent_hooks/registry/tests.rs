//! The registry is the single, complete vendor table (ADR-001).
use super::*;
use arc_ipc::jobs::usage;
use std::collections::BTreeSet;

/// Exactly one adapter per catalogue vendor, in catalogue order, each under
/// its own id, with domain-separated identity tags.
#[test]
fn every_catalogue_vendor_has_exactly_one_adapter_in_catalogue_order() {
    assert_eq!(Vendor::ALL.map(Vendor::id), VendorId::ALL);
    for vendor in Vendor::ALL {
        assert_eq!(Vendor::from_id(vendor.id()), vendor);
        let stored = usage::Vendor::from_adapter(vendor.adapter().identity_tag());
        assert_eq!(stored.map(usage::Vendor::vendor_id), Some(vendor.id()));
    }
    let tags: BTreeSet<_> = Vendor::ALL
        .iter()
        .map(|vendor| vendor.adapter().identity_tag())
        .collect();
    assert_eq!(tags.len(), Vendor::ALL.len());
}

/// The canonical spelling is the wire id; the historical `claude` stays an
/// alias; no two vendors share a spelling; anything else is refused.
#[test]
fn every_wire_id_and_alias_parses_and_nothing_else_does() {
    let mut seen = BTreeSet::new();
    for vendor in Vendor::ALL {
        let adapter = vendor.adapter();
        assert_eq!(Vendor::parse(adapter.id().as_str()), Some(vendor));
        assert!(seen.insert(adapter.id().as_str()));
        if let Some(alias) = adapter.alias() {
            assert_eq!(Vendor::parse(alias), Some(vendor));
            assert!(seen.insert(alias), "{alias}");
        }
        let value = vendor.to_possible_value().unwrap();
        assert_eq!(value.get_name(), adapter.id().as_str());
        assert!(<Vendor as ValueEnum>::from_str(adapter.id().as_str(), false).is_ok());
    }
    assert_eq!(Vendor::parse("claude"), Some(Vendor::Claude));
    assert_eq!(Vendor::parse("codex"), Some(Vendor::Codex));
    assert_eq!(Vendor::parse("cursor"), Some(Vendor::Cursor));
    assert!(<Vendor as ValueEnum>::from_str("claude", false).is_ok());
    for unknown in ["Claude", "claude code", "kiro-cli", "cmd", "", "open-code"] {
        assert_eq!(Vendor::parse(unknown), None, "{unknown}");
    }
    let listed = spellings();
    for name in &seen {
        assert!(listed.split(", ").any(|listed| listed == *name), "{name}");
    }
    assert_eq!(listed.split(", ").count(), seen.len());
}

/// Every vendor documents a user scope; a scope matches only its own kind.
#[test]
fn every_adapter_documents_its_scopes() {
    for vendor in Vendor::ALL {
        let scopes = vendor.adapter().documented_scopes();
        assert!(scopes.iter().any(|s| s.matches(Scope::User)), "{vendor:?}");
        for scope in scopes {
            assert!(!scope.paths.is_empty(), "{vendor:?}");
            assert_ne!(scope.matches(Scope::User), scope.matches(Scope::Workspace));
        }
    }
}

/// A not-yet-supported refusal names the vendor and the Managed Launcher.
#[test]
fn a_not_yet_supported_refusal_names_the_vendor_and_its_launch_command() {
    for id in VendorId::ALL {
        let text = InstallError::NotYetSupported(id).to_string();
        assert!(text.starts_with("ADAPTER_NOT_YET_SUPPORTED\n"), "{text}");
        assert!(text.contains(id.display_name()), "{text}");
        assert!(
            text.contains(&format!("arcctl launch {} -- ", id.as_str())),
            "{text}"
        );
        assert!(text.contains("nothing was written"), "{text}");
    }
    assert_eq!(InstallError::from("refused").to_string(), "refused");
}

/// The Managed Launcher records each vendor under its own stored id.
#[test]
fn every_launcher_records_the_declared_vendor() {
    for vendor in Vendor::ALL {
        let spec = vendor.adapter().launcher().unwrap();
        assert_eq!(spec.vendor.vendor_id(), vendor.id());
    }
}
