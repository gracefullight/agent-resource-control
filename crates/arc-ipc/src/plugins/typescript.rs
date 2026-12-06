//! Explicit test-only export, using the existing ts-rs/serde contract mechanism.
use super::*;
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
use ts_rs::{Config, TS};

fn generated() -> String {
    let cfg = Config::new();
    let mut out = String::from(
        "// Generated from Rust arc-ipc::plugins by ts-rs 12.0.1 and serde. Do not edit.\n\
         // biome-ignore-all format: Preserve reproducible Rust declarations.\n\
         // Regenerate: ARC_PLUGINS_EXPORT=1 cargo test -p arc-ipc --lib plugins::typescript::regenerate -- --exact\n\
         // Nullable fields are required; vendors arrive in VendorId::ALL order.\n\n",
    );
    out.push_str(&format!(
        "export const PLUGINS_CAPABILITY = {};\nexport const PLUGINS_OPERATION_LIST = {};\n",
        json!(CAPABILITY),
        json!(OPERATION_LIST)
    ));
    out.push_str(&format!(
        "export const VENDOR_IDS = {} as const;\n",
        json!(VendorId::ALL)
    ));
    out.push_str(&format!(
        "export const PLUGINS_SWITCH_CAPABILITY = {};\nexport const PLUGINS_SWITCH_OPERATION_SET = {};\nexport const PLUGINS_SWITCHABLE = {} as const;\nexport const PLUGINS_CATALOGUE_INFO_CAPABILITY = {};\n",
        json!(switch::CAPABILITY),
        json!(switch::OPERATION_SET),
        json!(switch::SWITCHABLE),
        json!(info::CAPABILITY)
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
        Scope::decl(&cfg),
        UnavailableReason::decl(&cfg),
        Detection::decl(&cfg),
        CoverageMode::decl(&cfg),
        Observation::<bool>::decl(&cfg),
        VendorRecord::decl(&cfg),
        PluginCatalogueReport::decl(&cfg),
        CatalogueRequest::decl(&cfg),
        switch::SetPluginSwitchRequest::decl(&cfg),
        switch::PluginSwitchState::decl(&cfg),
        switch::PluginSwitchMutation::decl(&cfg),
        health::HealthScope::decl(&cfg),
        health::HealthStep::decl(&cfg),
        health::HealthState::decl(&cfg),
        health::OverrideWarning::decl(&cfg),
        health::VendorHealth::decl(&cfg),
        health::HealthReport::decl(&cfg),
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

/// A wire-shape sample covering every detection state and observation form.
/// It is a contract fixture, not a statement about any vendor's support.
pub(super) fn sample_report() -> PluginCatalogueReport {
    let vendors = VendorId::ALL
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let detections = match index % 3 {
                0 => vec![
                    Detection::NotInstalled {
                        scope: Scope::Global,
                    },
                    Detection::Installed {
                        scope: Scope::User,
                        version: "1.2.3".into(),
                        location: "/fixture/home/.local/bin/tool".into(),
                    },
                    Detection::Unavailable {
                        scope: Scope::Project,
                        reason: UnavailableReason::ProjectScopeNotRequested,
                    },
                ],
                1 => vec![Detection::Unavailable {
                    scope: Scope::User,
                    reason: UnavailableReason::Timeout,
                }],
                _ => vec![],
            };
            VendorRecord {
                descriptor: AdapterDescriptor {
                    vendor_id: *id,
                    display_name: id.display_name().into(),
                    surface: Surface::Cli,
                    adapter_version: None,
                    supported_host_versions: None,
                    capabilities: vec![CapabilityDeclaration {
                        name: AdapterCapability::ToolPre,
                        status: CapabilityStatus::Documented,
                    }],
                    event_paths: vec![EventPath {
                        event: "PreToolUse".into(),
                        enforcement: Enforcement::Unsupported,
                    }],
                    marketplace_link: None,
                    minimum_protocol_version: crate::PROTOCOL_VERSION,
                    info: None,
                    install_routes: Vec::new(),
                },
                detections,
                mode: CoverageMode::Observe,
                mode_reason: "ARC has no adapter for this vendor".into(),
                enabled: Observation::Unavailable {
                    reason: "not observed by ARC".into(),
                },
                connected: Observation::Observed { value: false },
                local_hook_supported: Observation::Unavailable {
                    reason: "not observed by ARC".into(),
                },
                policy_coverage: Observation::Unavailable {
                    reason: "not observed by ARC".into(),
                },
            }
        })
        .collect();
    PluginCatalogueReport {
        schema_version: SCHEMA_VERSION,
        vendors,
    }
}

/// The vendors whose sample descriptor declares an ARC adapter. This is the
/// sample's own adapter set, independent of which vendors have a switch.
const SAMPLE_ADAPTERS: [VendorId; 3] = [VendorId::ClaudeCode, VendorId::Codex, VendorId::Cursor];

/// The same sample with every descriptor's catalogue information: an
/// install command for the sample adapters, a no-adapter statement for the
/// rest. Wire shape only; Lane C's descriptors carry the cited values.
pub(super) fn sample_info_report() -> PluginCatalogueReport {
    let mut report = sample_report();
    for record in &mut report.vendors {
        let adapter = SAMPLE_ADAPTERS.contains(&record.vendor_id());
        if adapter {
            record.descriptor.adapter_version = Some("1".into());
        }
        record.descriptor.info = Some(CatalogueInfo {
            summary: "Fixture summary.".into(),
            vendor_os: vec![OsName::Macos, OsName::Linux],
            arc_tested_os: if adapter { vec![OsName::Macos] } else { vec![] },
            permission_description: "Fixture permission description.".into(),
            call_to_action: if adapter {
                CallToAction {
                    kind: CallToActionKind::InstallCommand,
                    text: format!("{}fixture --scope user", info::INSTALL_COMMAND_PREFIX),
                }
            } else {
                CallToAction {
                    kind: CallToActionKind::NoAdapter,
                    text: "No ARC adapter; ARC writes no hooks for this vendor.".into(),
                }
            },
        });
    }
    report
}

/// Switch wire samples: a default-ON read, a committed change and a no-op.
pub(super) fn switch_samples() -> Value {
    use switch::*;
    let off = PluginSwitchState {
        vendor: VendorId::Cursor,
        enabled: false,
        revision: 1,
        updated_at_ms: Some(1_000),
    };
    let set = SetPluginSwitchRequest {
        vendor: VendorId::Cursor,
        enabled: false,
    };
    let changed = PluginSwitchMutation {
        vendor: VendorId::Cursor,
        before: true,
        after: false,
        changed: true,
        switch: off.clone(),
    };
    let unchanged = PluginSwitchMutation {
        before: false,
        changed: false,
        ..changed.clone()
    };
    assert!(changed.is_valid_for(&set) && unchanged.is_valid_for(&set));
    json!({"requests":[set],"states":[PluginSwitchState::default_on(VendorId::ClaudeCode), off],
        "mutations":[changed, unchanged]})
}

/// One health report covering every state; wire shape only.
pub(super) fn sample_health() -> health::HealthReport {
    use health::*;
    let mut report = HealthReport {
        schema_version: health::SCHEMA_VERSION,
        scope: HealthScope::User,
        vendors: vec![
            VendorHealth {
                vendor: VendorId::ClaudeCode,
                health: HealthState::Pass,
                probe_job_id: Some("0123456789abcdef0123456789abcdef".into()),
                override_warnings: vec![OverrideWarning {
                    vendor: VendorId::ClaudeCode,
                    settings_file: "/fixture/home/.claude/settings.json".into(),
                    arc_position: 1,
                    overriding_position: 2,
                }],
            },
            VendorHealth {
                vendor: VendorId::Codex,
                health: HealthState::Fail {
                    failed_step: HealthStep::ExecutePath,
                    reason: "Fixture reason.".into(),
                    fix: "arcctl hooks install codex --scope user".into(),
                },
                probe_job_id: None,
                override_warnings: vec![],
            },
        ],
    };
    // Every other switchable vendor is reported Off, in `SWITCHABLE` order.
    report.vendors.extend(
        switch::SWITCHABLE
            .iter()
            .skip(2)
            .map(|vendor| VendorHealth {
                vendor: *vendor,
                health: HealthState::Off,
                probe_job_id: None,
                override_warnings: vec![],
            }),
    );
    assert!(report.is_valid());
    report
}

fn fixture_values() -> Value {
    let report = sample_report();
    assert!(report.is_valid());
    let info = sample_info_report();
    assert!(info.is_valid());
    json!({"generatedFrom":"Rust arc-ipc::plugins; explicit test-only export",
        "capability":CAPABILITY,"operation":OPERATION_LIST,"vendorIds":VendorId::ALL,
        "displayNames":VendorId::ALL.map(VendorId::display_name),
        "requests":[{"project_root":null},{"project_root":"/fixture/project"}],
        "reports":[report],
        "infoCapability":info::CAPABILITY,
        "infoRequests":[{"project_root":null,"catalogue_info":true}],
        "infoReports":[info],
        "switchCapability":switch::CAPABILITY,"switchable":switch::SWITCHABLE,
        "switch":switch_samples(),
        "health":[sample_health()]})
}

/// The fixture as serde pretty-prints it, with each array of scalars that
/// fits in 80 columns on one line, as the desktop's Biome formatter keeps
/// it, so the generated file stays Biome-clean.
fn fixture_text() -> String {
    let pretty = serde_json::to_string_pretty(&fixture_values()).unwrap();
    let lines: Vec<&str> = pretty.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.ends_with('[') {
            let mut items = Vec::new();
            let mut j = i + 1;
            while let Some(item) = lines.get(j).map(|l| l.trim()) {
                if item.starts_with(']') || item.ends_with('{') || item.ends_with('[') {
                    break;
                }
                items.push(item.trim_end_matches(','));
                j += 1;
            }
            if let Some(close) = lines
                .get(j)
                .map(|l| l.trim())
                .filter(|c| c.starts_with(']'))
            {
                let joined = format!("{line}{}{close}", items.join(", "));
                if !items.is_empty() && joined.len() <= 80 {
                    out.push(joined);
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(line.to_owned());
        i += 1;
    }
    out.join("\n") + "\n"
}

fn paths() -> (PathBuf, PathBuf) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    (
        root.join("apps/desktop/src/bridge/plugins.generated.ts"),
        root.join("apps/desktop/tests/fixtures/plugins-wire.json"),
    )
}

#[test]
fn generated_types_are_current_without_writing() {
    let (wire, fixtures) = paths();
    assert_eq!(fs::read_to_string(wire).unwrap(), generated());
    let expected = fixture_text();
    assert_eq!(fs::read_to_string(fixtures).unwrap(), expected);
}

#[test]
fn regenerate() {
    let (wire, fixtures) = paths();
    if std::env::var_os("ARC_PLUGINS_EXPORT").as_deref() == Some(std::ffi::OsStr::new("1")) {
        fs::write(&wire, generated()).unwrap();
        fs::write(&fixtures, fixture_text()).unwrap();
    }
    assert_eq!(fs::read_to_string(wire).unwrap(), generated());
    assert_eq!(fs::read_to_string(fixtures).unwrap(), fixture_text());
}
