//! Explicit test-only export of the community adapter SDK contract
//! (VND-017; SRS §5.4), by the same ts-rs/serde route as [`super::typescript`].
//! `packages/plugin-sdk/src/adapter-contract.ts` must equal [`generated`];
//! any structural change to the Rust types fails
//! [`sdk_contract_is_current_without_writing`] until the file is regenerated.
use super::{sdk::*, *};
use serde_json::json;
use std::{fs, path::PathBuf};
use ts_rs::{Config, TS};

fn generated() -> String {
    let cfg = Config::new();
    let mut out = String::from(
        "// Generated from Rust arc-ipc::plugins::sdk by ts-rs 12.0.1 and serde. Do not edit.\n\
         // Rust is the source of truth (SRS §5.4); its structure wins over the SRS sketch.\n\
         // Regenerate: ARC_SDK_EXPORT=1 cargo test -p arc-ipc --lib plugins::sdk_typescript::regenerate -- --exact\n\
         // Nullable fields are required on output; absent ones decode as null.\n\n",
    );
    out.push_str(&format!(
        "export const PROTOCOL_VERSION = {};\nexport const MAX_ENVELOPE_BYTES = {};\nexport const MAX_RESULT_BYTES = {};\nexport const MAX_ADAPTER_ID_BYTES = {};\nexport const OFFICIAL_VENDOR_IDS = {} as const;\nexport const COMMUNITY_SWITCH_ENV = {};\n",
        crate::PROTOCOL_VERSION,
        MAX_ENVELOPE_BYTES,
        MAX_RESULT_BYTES,
        MAX_ADAPTER_ID_BYTES,
        json!(VendorId::ALL),
        json!(COMMUNITY_SWITCH_ENV),
    ));
    for declaration in [
        VendorId::decl(&cfg),
        Surface::decl(&cfg),
        AdapterCapability::decl(&cfg),
        CapabilityStatus::decl(&cfg),
        Enforcement::decl(&cfg),
        CapabilityDeclaration::decl(&cfg),
        EventPath::decl(&cfg),
        VersionRange::decl(&cfg),
        MarketplaceLink::decl(&cfg),
        InstallRouteKind::decl(&cfg),
        ListingStatus::decl(&cfg),
        InstallRoute::decl(&cfg),
        OsName::decl(&cfg),
        CallToActionKind::decl(&cfg),
        CallToAction::decl(&cfg),
        CatalogueInfo::decl(&cfg),
        AdapterDescriptor::decl(&cfg),
        ToolExecutionEnvelope::decl(&cfg),
        AdapterPreExecutionResult::decl(&cfg),
    ] {
        out.push_str("export ");
        out.push_str(&declaration);
        out.push('\n');
    }
    out.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../packages/plugin-sdk/src/adapter-contract.ts")
}

#[test]
fn sdk_contract_is_current_without_writing() {
    let committed = fs::read_to_string(path()).unwrap();
    assert_eq!(committed, generated());
    for name in [
        "AdapterDescriptor",
        "ToolExecutionEnvelope",
        "AdapterPreExecutionResult",
    ] {
        assert!(
            committed.contains(&format!("export type {name} = ")),
            "{name}"
        );
    }
}

#[test]
fn regenerate() {
    if std::env::var_os("ARC_SDK_EXPORT").as_deref() == Some(std::ffi::OsStr::new("1")) {
        fs::write(path(), generated()).unwrap();
    }
    assert_eq!(fs::read_to_string(path()).unwrap(), generated());
}
