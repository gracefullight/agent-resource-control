//! Lane B: the deterministic coverage resolution (AT-PLG-04), a pure
//! function over one descriptor and its detections. Precedence: no adapter
//! → Observe; adapter but host version outside the tested range (or no
//! tested range, or no comparable installed version) → Observe; adapter in
//! range without a tested `command.rewrite` → Guard; otherwise only a mode
//! an existing passing test proves (Rewrite for a contract-tested
//! `command.rewrite` on a `rewrite` event path). Managed is never produced:
//! the Managed Launcher (`arcctl launch`) is a fallback the user selects
//! per run, not a descriptor grade. Unobserved fields are `unavailable`,
//! never false.
use arc_ipc::plugins::{
    AdapterCapability, AdapterDescriptor, CapabilityStatus, CoverageMode, Detection, Enforcement,
    Observation, UnavailableReason, VersionRange,
};

pub(crate) struct Resolution {
    pub(crate) mode: CoverageMode,
    pub(crate) mode_reason: String,
    pub(crate) enabled: Observation<bool>,
    pub(crate) connected: Observation<bool>,
    pub(crate) local_hook_supported: Observation<bool>,
    pub(crate) policy_coverage: Observation<String>,
}

pub(crate) const NOT_OBSERVED: &str = "not observed by ARC";
pub(crate) const NO_ADAPTER: &str = "ARC has no adapter for this vendor";
/// Longest normalized version a reason quotes; longer ones are not compared.
const MAX_VERSION_BYTES: usize = 32;

pub(crate) fn unobserved<T>() -> Observation<T> {
    Observation::Unavailable {
        reason: NOT_OBSERVED.into(),
    }
}

/// Dotted-numeric components of a reported version: the first
/// whitespace-separated token that, after an optional leading `v`, starts
/// with a digit, cut at its leading run of digits and dots
/// (`2.1.327 (Claude Code)` → 2.1.327, `codex-cli 0.5.0` → 0.5.0,
/// `2026.11.13-eacade1` → 2026.11.13). `None` when nothing comparable is
/// present.
pub(crate) fn parse_version(reported: &str) -> Option<Vec<u64>> {
    reported.split_whitespace().find_map(|token| {
        let token = token.strip_prefix('v').unwrap_or(token);
        if !token.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let end = token
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(token.len());
        let numeric = token[..end].trim_end_matches('.');
        if numeric.len() > MAX_VERSION_BYTES {
            return None;
        }
        numeric
            .split('.')
            .map(|part| part.parse::<u64>().ok())
            .collect()
    })
}

fn ordering(left: &[u64], right: &[u64]) -> std::cmp::Ordering {
    let length = left.len().max(right.len());
    (0..length)
        .map(|i| {
            let a = left.get(i).copied().unwrap_or(0);
            let b = right.get(i).copied().unwrap_or(0);
            a.cmp(&b)
        })
        .find(|order| order.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

fn inside(version: &[u64], range: &VersionRange) -> bool {
    match (parse_version(&range.minimum), parse_version(&range.maximum)) {
        (Some(minimum), Some(maximum)) => {
            ordering(version, &minimum).is_ge() && ordering(version, &maximum).is_le()
        }
        _ => false,
    }
}

fn join(version: &[u64]) -> String {
    version
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

/// The tested range as a reason quotes it.
pub(crate) fn range_text(range: Option<&VersionRange>) -> String {
    match range {
        None => "(none tested)".into(),
        Some(range) if range.minimum == range.maximum => range.minimum.clone(),
        Some(range) => format!("{} to {}", range.minimum, range.maximum),
    }
}

fn reason_text(reason: UnavailableReason) -> &'static str {
    match reason {
        UnavailableReason::Timeout => "version query timed out",
        UnavailableReason::UnreadableManifest => "manifest unreadable",
        UnavailableReason::VersionQueryFailed => "version query failed",
        UnavailableReason::ProjectScopeNotRequested => "project scope not requested",
    }
}

/// `command.rewrite` is proven only by a contract-tested declaration and an
/// event path the adapter actually rewrites.
fn rewrite_tested(descriptor: &AdapterDescriptor) -> bool {
    descriptor.capabilities.iter().any(|c| {
        c.name == AdapterCapability::CommandRewrite && c.status >= CapabilityStatus::ContractTest
    }) && descriptor
        .event_paths
        .iter()
        .any(|e| e.enforcement == Enforcement::Rewrite)
}

fn mode(descriptor: &AdapterDescriptor, detections: &[Detection]) -> (CoverageMode, String) {
    let observe = |reason: String| (CoverageMode::Observe, reason);
    if descriptor.adapter_version.is_none() {
        return observe(NO_ADAPTER.into());
    }
    let range = descriptor.supported_host_versions.as_ref();
    let tested = range_text(range);
    // A scope whose version could not be read may hold any version. The
    // desktop's missing project root is not a reading failure.
    if let Some(reason) = detections.iter().find_map(|d| match d {
        Detection::Unavailable { reason, .. }
            if *reason != UnavailableReason::ProjectScopeNotRequested =>
        {
            Some(*reason)
        }
        _ => None,
    }) {
        return observe(format!(
            "installed version not observed ({}); tested range {tested}",
            reason_text(reason)
        ));
    }
    let installed: Vec<&str> = detections
        .iter()
        .filter_map(|d| match d {
            Detection::Installed { version, .. } => Some(version.as_str()),
            _ => None,
        })
        .collect();
    if installed.is_empty() {
        return observe(format!(
            "no installed version observed; tested range {tested}"
        ));
    }
    let mut versions = Vec::new();
    for reported in installed {
        let Some(version) = parse_version(reported) else {
            return observe(format!(
                "installed version is not comparable; tested range {tested}"
            ));
        };
        if !range.is_some_and(|range| inside(&version, range)) {
            return observe(format!(
                "version {} is outside tested range {tested}",
                join(&version)
            ));
        }
        versions.push(join(&version));
    }
    let shown = versions.join(", ");
    if rewrite_tested(descriptor) {
        (
            CoverageMode::Rewrite,
            format!("version {shown} is inside tested range {tested}"),
        )
    } else {
        (
            CoverageMode::Guard,
            format!(
                "version {shown} is inside tested range {tested}; command rewrite is not tested"
            ),
        )
    }
}

/// The contract precedence, deterministic over the descriptor and the
/// detections. `enabled` is the vendor's switch as the caller read it
/// (`plugins_switch_dispatch::enabled_field`); it is carried unchanged.
pub(crate) fn resolve(
    descriptor: &AdapterDescriptor,
    detections: &[Detection],
    enabled: Observation<bool>,
) -> Resolution {
    let (mode, mode_reason) = mode(descriptor, detections);
    Resolution {
        mode,
        mode_reason,
        enabled,
        connected: unobserved(),
        local_hook_supported: unobserved(),
        policy_coverage: unobserved(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::descriptors::{adapterless, descriptor};
    use super::*;
    use arc_ipc::plugins::{Scope, VendorId};

    fn installed(scope: Scope, version: &str) -> Detection {
        Detection::Installed {
            scope,
            version: version.into(),
            location: "/fixture/bin/tool".into(),
        }
    }
    fn unavailable(scope: Scope, reason: UnavailableReason) -> Detection {
        Detection::Unavailable { scope, reason }
    }
    fn resolved(vendor: VendorId, detections: &[Detection]) -> (CoverageMode, String) {
        let resolution = resolve(&descriptor(vendor), detections, unobserved());
        (resolution.mode, resolution.mode_reason)
    }
    #[test]
    fn versions_parse_from_their_leading_dotted_numeric_run() {
        assert_eq!(
            parse_version("2.1.327 (Claude Code)"),
            Some(vec![2, 1, 327])
        );
        assert_eq!(parse_version("v0.5.0"), Some(vec![0, 5, 0]));
        assert_eq!(
            parse_version("2026.11.13-eacade1"),
            Some(vec![2026, 11, 13])
        );
        assert_eq!(parse_version("3."), Some(vec![3]));
        assert_eq!(parse_version("codex-cli 0.5.0"), Some(vec![0, 5, 0]));
        assert_eq!(parse_version("kiro-cli v1.0"), Some(vec![1, 0]));
        for none in ["", "beta", "x1.2", "1..2", &"1".repeat(33)] {
            assert_eq!(parse_version(none), None, "{none}");
        }
    }

    /// AT-PLG-04 items 1-3: every adapterless vendor, installed or not, in
    /// any scope and at any version, is Observe with the no-adapter reason.
    /// Each of the eight ids is resolved from its descriptor with the
    /// adapter stripped, so the guarantee holds whichever vendors have
    /// gained an adapter.
    #[test]
    fn every_adapterless_vendor_is_observe_whatever_is_installed() {
        for vendor in adapterless::VENDORS {
            let descriptor = adapterless::without_adapter(vendor);
            for detections in [
                vec![],
                vec![installed(Scope::User, "1.0.0")],
                vec![
                    installed(Scope::Global, "99.0"),
                    installed(Scope::User, "3.4.0"),
                ],
                vec![unavailable(Scope::User, UnavailableReason::Timeout)],
            ] {
                let resolution = resolve(&descriptor, &detections, unobserved());
                assert_eq!(
                    (resolution.mode, resolution.mode_reason),
                    (CoverageMode::Observe, NO_ADAPTER.into()),
                    "{vendor:?} {detections:?}"
                );
            }
        }
    }

    /// AT-PLG-04 item 4: a Claude Code, Codex or Cursor version outside the
    /// tested range is Observe and names the version and the range.
    #[test]
    fn adapter_versions_outside_the_tested_range_are_observe() {
        for (vendor, version, expected) in [
            (
                VendorId::ClaudeCode,
                "3.0.0 (Claude Code)",
                "version 3.0.0 is outside tested range 2.1.327",
            ),
            (
                VendorId::ClaudeCode,
                "2.1.326",
                "version 2.1.326 is outside tested range 2.1.327",
            ),
            (
                VendorId::Cursor,
                "2025.1.1",
                "version 2025.1.1 is outside tested range 2026.11.13",
            ),
            (
                VendorId::Codex,
                "0.5.0",
                "version 0.5.0 is outside tested range (none tested)",
            ),
        ] {
            assert_eq!(
                resolved(vendor, &[installed(Scope::User, version)]),
                (CoverageMode::Observe, expected.into())
            );
        }
        // One scope out of range is enough, whichever scope it is.
        assert_eq!(
            resolved(
                VendorId::ClaudeCode,
                &[
                    installed(Scope::Global, "2.1.327"),
                    installed(Scope::User, "2.2.0")
                ]
            ),
            (
                CoverageMode::Observe,
                "version 2.2.0 is outside tested range 2.1.327".into()
            )
        );
    }

    /// No observed version, or a scope whose version could not be read, is
    /// never treated as in range.
    #[test]
    fn unobserved_or_unreadable_versions_are_observe() {
        assert_eq!(
            resolved(
                VendorId::ClaudeCode,
                &[Detection::NotInstalled { scope: Scope::User }]
            ),
            (
                CoverageMode::Observe,
                "no installed version observed; tested range 2.1.327".into()
            )
        );
        for (reason, text) in [
            (UnavailableReason::Timeout, "version query timed out"),
            (UnavailableReason::UnreadableManifest, "manifest unreadable"),
            (
                UnavailableReason::VersionQueryFailed,
                "version query failed",
            ),
        ] {
            assert_eq!(
                resolved(
                    VendorId::Cursor,
                    &[
                        installed(Scope::Global, "2026.11.13"),
                        unavailable(Scope::User, reason)
                    ]
                ),
                (
                    CoverageMode::Observe,
                    format!("installed version not observed ({text}); tested range 2026.11.13")
                )
            );
        }
        assert_eq!(
            resolved(VendorId::ClaudeCode, &[installed(Scope::User, "nightly")]),
            (
                CoverageMode::Observe,
                "installed version is not comparable; tested range 2.1.327".into()
            )
        );
        assert_eq!(
            resolved(VendorId::Codex, &[]),
            (
                CoverageMode::Observe,
                "no installed version observed; tested range (none tested)".into()
            )
        );
    }

    /// Only a recorded, contract-tested version with a tested rewrite path is
    /// Rewrite; the desktop's missing project root does not block it.
    #[test]
    fn tested_versions_with_a_tested_rewrite_path_are_rewrite() {
        assert_eq!(
            resolved(
                VendorId::ClaudeCode,
                &[
                    installed(Scope::User, "2.1.327 (Claude Code)"),
                    unavailable(Scope::Project, UnavailableReason::ProjectScopeNotRequested)
                ]
            ),
            (
                CoverageMode::Rewrite,
                "version 2.1.327 is inside tested range 2.1.327".into()
            )
        );
        assert_eq!(
            resolved(
                VendorId::Cursor,
                &[installed(Scope::Global, "2026.11.13-eacade1")]
            )
            .0,
            CoverageMode::Rewrite
        );
    }

    /// The Guard step of the precedence, over fabricated descriptors: in
    /// range without a tested rewrite. No real vendor reaches it now.
    #[test]
    fn in_range_without_a_tested_rewrite_is_guard_never_rewrite() {
        let detections = [installed(Scope::User, "2.1.327")];
        let mut untested = descriptor(VendorId::ClaudeCode);
        for capability in &mut untested.capabilities {
            if capability.name == AdapterCapability::CommandRewrite {
                capability.status = CapabilityStatus::Documented;
            }
        }
        let mut no_path = descriptor(VendorId::ClaudeCode);
        for path in &mut no_path.event_paths {
            if path.enforcement == Enforcement::Rewrite {
                path.enforcement = Enforcement::Guard;
            }
        }
        for fabricated in [untested, no_path] {
            let resolution = resolve(&fabricated, &detections, unobserved());
            assert_eq!(resolution.mode, CoverageMode::Guard);
            assert_eq!(
                resolution.mode_reason,
                "version 2.1.327 is inside tested range 2.1.327; command rewrite is not tested"
            );
        }
        let mut wide = descriptor(VendorId::ClaudeCode);
        wide.supported_host_versions = Some(VersionRange {
            minimum: "2.1".into(),
            maximum: "2.3.0".into(),
        });
        assert_eq!(
            resolve(&wide, &[installed(Scope::User, "2.2.9")], unobserved()).mode_reason,
            "version 2.2.9 is inside tested range 2.1 to 2.3.0"
        );
        assert_eq!(
            resolve(&wide, &[installed(Scope::User, "2.3.1")], unobserved()).mode,
            CoverageMode::Observe
        );
    }

    /// Managed is never produced, every unobserved field is `unavailable`
    /// with the plain reason, never false, and `enabled` is the caller's
    /// switch reading, carried unchanged.
    #[test]
    fn managed_is_never_produced_and_unobserved_fields_are_unavailable() {
        let samples = [
            vec![],
            vec![installed(Scope::User, "2.1.327")],
            vec![installed(Scope::Global, "2026.11.13")],
            vec![installed(Scope::User, "9.9.9")],
        ];
        for vendor in VendorId::ALL {
            for detections in &samples {
                let off = Observation::Observed { value: false };
                assert_eq!(
                    resolve(&descriptor(vendor), detections, off.clone()).enabled,
                    off
                );
                let resolution = resolve(&descriptor(vendor), detections, unobserved());
                assert_ne!(resolution.mode, CoverageMode::Managed);
                for field in [
                    &resolution.enabled,
                    &resolution.connected,
                    &resolution.local_hook_supported,
                ] {
                    assert_eq!(
                        field,
                        &Observation::Unavailable {
                            reason: NOT_OBSERVED.into()
                        }
                    );
                }
                assert_eq!(
                    resolution.policy_coverage,
                    Observation::Unavailable {
                        reason: NOT_OBSERVED.into()
                    }
                );
                assert!(resolution.mode_reason.len() <= arc_ipc::plugins::MAX_TEXT_BYTES);
            }
        }
    }
}
