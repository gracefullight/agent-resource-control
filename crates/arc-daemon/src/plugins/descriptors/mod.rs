//! Lane B: one AdapterDescriptor per vendor (VND-004; SRS §5.2-§5.4). Each
//! capability carries its §5.3 status, capped by existing passing evidence:
//! `contract-test` at most, and only where a named passing test exercises
//! it, `documented` otherwise, never `release-eligible`. All 11 vendors have
//! an ARC adapter; a vendor's declaration lives in one function:
//! `adapters.rs` (Claude Code, Codex, Cursor) or `vendors/<vendor>.rs` (the
//! eight phase-2 adapters, none with a tested host range). Each documented
//! hook event ARC does not implement is `unsupported`.
//! Vendor facts come from the cited table in `docs/requirements/closing.md`
//! ("Vendor fact table") and SRS §5.3 L360-L374; no listing URL there names
//! an ARC entry, so every `marketplace_link` is absent.
use arc_ipc::plugins::{
    AdapterCapability, AdapterDescriptor, CapabilityDeclaration, CapabilityStatus, Enforcement,
    EventPath, Surface, VendorId, VersionRange,
};

#[cfg(test)]
pub(crate) mod adapterless;
mod adapters;
#[cfg(test)]
pub(crate) mod cases;
mod info;
mod install_routes;
mod vendors;

pub(crate) use info::catalogue_info;
pub(crate) use install_routes::install_routes;

/// The version of ARC's own hook adapter wire for a vendor it supports.
pub(crate) const ADAPTER_VERSION: &str = "1";

/// The one dispatch by vendor. Each arm names the single function that owns
/// that vendor's declaration (`adapters.rs` for the three hook adapters,
/// `vendors/<vendor>.rs` for the others), so a vendor that gains an adapter
/// changes its own function and no other file. The match is exhaustive: a
/// new `VendorId` fails to compile until it is given a declaration here.
pub(crate) fn descriptor(vendor: VendorId) -> AdapterDescriptor {
    match vendor {
        VendorId::ClaudeCode => adapters::claude_code(),
        VendorId::Codex => adapters::codex(),
        VendorId::Cursor => adapters::cursor(),
        VendorId::Antigravity => vendors::antigravity::descriptor(),
        VendorId::GrokBuild => vendors::grok_build::descriptor(),
        VendorId::Kiro => vendors::kiro::descriptor(),
        VendorId::QwenCode => vendors::qwen_code::descriptor(),
        VendorId::DeepseekHarness => vendors::deepseek_harness::descriptor(),
        VendorId::Pi => vendors::pi::descriptor(),
        VendorId::CommandCode => vendors::command_code::descriptor(),
        VendorId::Opencode => vendors::opencode::descriptor(),
    }
}

/// The fields every descriptor shares; `adapter` carries ARC's adapter
/// version and the host range named passing tests exercise.
fn build(
    vendor: VendorId,
    adapter: Option<Option<VersionRange>>,
    capabilities: &[(AdapterCapability, CapabilityStatus)],
    event_paths: &[(&str, Enforcement)],
) -> AdapterDescriptor {
    AdapterDescriptor {
        vendor_id: vendor,
        display_name: vendor.display_name().into(),
        surface: Surface::Cli,
        adapter_version: adapter.as_ref().map(|_| ADAPTER_VERSION.into()),
        supported_host_versions: adapter.flatten(),
        capabilities: capabilities
            .iter()
            .map(|(name, status)| CapabilityDeclaration {
                name: *name,
                status: *status,
            })
            .collect(),
        event_paths: event_paths
            .iter()
            .map(|(event, enforcement)| EventPath {
                event: (*event).into(),
                enforcement: *enforcement,
            })
            .collect(),
        marketplace_link: None,
        minimum_protocol_version: arc_ipc::PROTOCOL_VERSION,
        info: None,
        install_routes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::plugins::Enforcement::*;

    /// VND-004 items 1-4 and 6, stated so they stay true when a vendor gains
    /// an adapter: one valid descriptor per vendor, no marketplace link, no
    /// capability above `contract-test` (so never `release-eligible`), and a
    /// descriptor without an adapter declares no range, nothing above
    /// `documented` and only `unsupported` event paths. Which vendors have
    /// an adapter is read from the descriptors, never listed here.
    #[test]
    fn each_vendor_has_one_valid_descriptor_within_the_status_cap() {
        for vendor in VendorId::ALL {
            let d = descriptor(vendor);
            assert!(d.is_valid(), "{vendor:?}");
            assert_eq!(d.vendor_id, vendor);
            assert_eq!(d.display_name, vendor.display_name(), "{vendor:?}");
            assert_eq!(d.marketplace_link, None, "{vendor:?}: no cited listing");
            assert!(!d.event_paths.is_empty(), "{vendor:?}");
            for c in &d.capabilities {
                assert!(
                    c.status <= CapabilityStatus::ContractTest,
                    "{vendor:?} {:?} is above contract-test",
                    c.name
                );
                assert_ne!(c.status, CapabilityStatus::ReleaseEligible, "{vendor:?}");
            }
            if d.adapter_version.is_none() {
                assert_eq!(d.supported_host_versions, None, "{vendor:?}");
                assert!(d
                    .capabilities
                    .iter()
                    .all(|c| c.status == CapabilityStatus::Documented));
                assert!(d.event_paths.iter().all(|e| e.enforcement == Unsupported));
            } else {
                assert_eq!(d.adapter_version.as_deref(), Some(ADAPTER_VERSION));
            }
        }
    }

    /// AT-PLG-04 item 4 at the descriptor: no vendor resolves above Observe
    /// unless its descriptor declares an adapter and a tested host range and
    /// the installed version is inside it. Without a range, every version
    /// (including the ones other vendors are tested at) stays Observe.
    #[test]
    fn no_adapter_path_resolves_above_observe_without_a_tested_range() {
        use super::super::downgrade::{resolve, unobserved};
        use arc_ipc::plugins::{CoverageMode, Detection, Scope};
        let installed = |version: &str| Detection::Installed {
            scope: Scope::User,
            version: version.into(),
            location: "/fixture/bin/tool".into(),
        };
        let mut versions: Vec<String> = ["0.0.1", "1.0.0", "2.1.327", "2026.11.13", "99.0"]
            .map(String::from)
            .into();
        for vendor in VendorId::ALL {
            let d = descriptor(vendor);
            if let Some(range) = &d.supported_host_versions {
                versions.extend([range.minimum.clone(), range.maximum.clone()]);
            }
        }
        for vendor in VendorId::ALL {
            let d = descriptor(vendor);
            let tested = d.adapter_version.is_some() && d.supported_host_versions.is_some();
            for version in &versions {
                let resolution = resolve(&d, &[installed(version)], unobserved());
                assert_ne!(resolution.mode, CoverageMode::Managed, "{vendor:?}");
                if resolution.mode != CoverageMode::Observe {
                    assert!(tested, "{vendor:?} {version}: {}", resolution.mode_reason);
                }
            }
            let nothing = resolve(&d, &[], unobserved());
            assert_eq!(nothing.mode, CoverageMode::Observe, "{vendor:?}");
        }
    }

    /// VND-004 items 2 and 5: the adapters' implemented paths and ranges.
    #[test]
    fn adapters_declare_only_their_tested_paths_and_ranges() {
        let paths = |vendor| {
            descriptor(vendor)
                .event_paths
                .into_iter()
                .map(|e| (e.event, e.enforcement))
                .collect::<Vec<_>>()
        };
        let owned = |list: &[(&str, Enforcement)]| {
            list.iter()
                .map(|(e, f)| ((*e).to_owned(), *f))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            paths(VendorId::ClaudeCode),
            owned(&[
                ("PreToolUse", Rewrite),
                ("PostToolUse", Unsupported),
                ("SessionStart", Observe),
                ("SessionEnd", Observe),
            ])
        );
        assert_eq!(
            paths(VendorId::Codex),
            owned(&[
                ("PreToolUse", Rewrite),
                ("PostToolUse", Unsupported),
                ("SessionStart", Unsupported),
            ])
        );
        assert_eq!(
            paths(VendorId::Cursor),
            owned(&[
                ("preToolUse", Rewrite),
                ("postToolUse", Unsupported),
                ("beforeShellExecution", Guard),
            ])
        );
        let range = |vendor| descriptor(vendor).supported_host_versions;
        let exact = |v: &str| {
            Some(VersionRange {
                minimum: v.into(),
                maximum: v.into(),
            })
        };
        assert_eq!(range(VendorId::ClaudeCode), exact("2.1.327"));
        assert_eq!(range(VendorId::Cursor), exact("2026.11.13"));
        assert_eq!(range(VendorId::Codex), None);
    }

    /// The eight phase-2 adapters: each declares exactly the hook paths its
    /// lane's passing tests prove (Rewrite for Lanes A and C, Guard for Lane
    /// B), every other hook `unsupported`, and no tested host range.
    #[test]
    fn the_eight_phase_2_adapters_declare_their_proven_paths_and_no_range() {
        let generic = |pre| {
            vec![
                ("PreToolUse", pre),
                ("PostToolUse", Unsupported),
                ("SessionStart", Unsupported),
            ]
        };
        let expected: [(VendorId, Vec<(&str, Enforcement)>); 8] = [
            (VendorId::Antigravity, generic(Rewrite)),
            (VendorId::GrokBuild, generic(Rewrite)),
            (VendorId::Kiro, generic(Guard)),
            (VendorId::QwenCode, generic(Rewrite)),
            (
                VendorId::DeepseekHarness,
                vec![("tools/pre-execute", Guard)],
            ),
            (
                VendorId::Pi,
                vec![
                    ("tool_call", Rewrite),
                    ("tool_execution_end", Unsupported),
                    ("user_bash", Unsupported),
                ],
            ),
            (VendorId::CommandCode, generic(Guard)),
            (
                VendorId::Opencode,
                vec![
                    ("shell.hook(\"create.before\")", Rewrite),
                    ("tool.hook(\"execute.before\")", Unsupported),
                ],
            ),
        ];
        for (vendor, paths) in expected {
            let d = descriptor(vendor);
            assert_eq!(d.adapter_version.as_deref(), Some(ADAPTER_VERSION));
            assert_eq!(d.supported_host_versions, None, "{vendor:?}");
            let found: Vec<_> = d
                .event_paths
                .iter()
                .map(|e| (e.event.as_str(), e.enforcement))
                .collect();
            assert_eq!(found, paths, "{vendor:?}");
            let status = |name| {
                d.capabilities
                    .iter()
                    .find(|c| c.name == name)
                    .map(|c| c.status)
            };
            assert_eq!(
                status(AdapterCapability::ToolPre),
                Some(CapabilityStatus::ContractTest)
            );
            let guard = paths.iter().any(|(_, f)| *f == Guard);
            let (tested, untested) = if guard {
                (
                    AdapterCapability::CommandBlock,
                    AdapterCapability::CommandRewrite,
                )
            } else {
                (
                    AdapterCapability::CommandRewrite,
                    AdapterCapability::CommandBlock,
                )
            };
            assert_eq!(
                status(tested),
                Some(CapabilityStatus::ContractTest),
                "{vendor:?}"
            );
            assert_eq!(status(untested), None, "{vendor:?}");
            for c in &d.capabilities {
                if ![AdapterCapability::ToolPre, tested].contains(&c.name) {
                    assert_eq!(
                        c.status,
                        CapabilityStatus::Documented,
                        "{vendor:?} {:?}",
                        c.name
                    );
                }
            }
        }
    }

    /// Kiro, Command Code and DeepSeek Harness document no command rewrite
    /// (SRS §5.3 L369, L371, L373): none declares `command.rewrite` at any
    /// status or a `rewrite` event path, whatever adapter it later gains.
    #[test]
    fn kiro_command_code_and_deepseek_declare_no_command_rewrite() {
        for vendor in [
            VendorId::Kiro,
            VendorId::CommandCode,
            VendorId::DeepseekHarness,
        ] {
            let d = descriptor(vendor);
            assert!(
                d.capabilities
                    .iter()
                    .all(|c| c.name != AdapterCapability::CommandRewrite),
                "{vendor:?}"
            );
            assert!(
                d.event_paths.iter().all(|e| e.enforcement != Rewrite),
                "{vendor:?}"
            );
        }
    }
}
