//! The AT-PLG-04 coverage contract as an independent oracle over a served
//! record. It reads only what the daemon served for that vendor (its
//! descriptor and its detections), never the served `mode` or reason, and
//! never a list of which vendors have an adapter, so the expectation stays
//! true whichever vendors gain an adapter. Precedence (AT-PLG-04; closing.md
//! VND-004): no adapter, or an installed
//! version outside the tested range, or no tested range, or no comparable
//! version, is Observe; an in-range adapter without a tested
//! `command.rewrite` on a `rewrite` path is Guard; otherwise Rewrite.
//! Managed is never expected. Shared with the desktop bridge test by path.
#![allow(dead_code)]
use arc_ipc::plugins::{
    AdapterCapability, CapabilityStatus, CoverageMode, Detection, Enforcement, UnavailableReason,
    VendorRecord, VersionRange,
};
use std::cmp::Ordering;

pub const NO_ADAPTER_REASON: &str = "ARC has no adapter for this vendor";

/// Dotted-numeric components of the first version-like token of `reported`
/// (`2.1.327 (Claude Code)`, `codex-cli 0.5.0`, `2026.11.13-eacade1`).
fn parse(reported: &str) -> Option<Vec<u64>> {
    reported.split_whitespace().find_map(|token| {
        let token = token.strip_prefix('v').unwrap_or(token);
        if !token.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let end = token
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(token.len());
        let numeric = token[..end].trim_end_matches('.');
        numeric.split('.').map(|p| p.parse::<u64>().ok()).collect()
    })
}

fn compare(left: &[u64], right: &[u64]) -> Ordering {
    (0..left.len().max(right.len()))
        .map(|i| {
            let a = left.get(i).copied().unwrap_or(0);
            let b = right.get(i).copied().unwrap_or(0);
            a.cmp(&b)
        })
        .find(|order| order.is_ne())
        .unwrap_or(Ordering::Equal)
}

fn inside(version: &[u64], range: &VersionRange) -> bool {
    match (parse(&range.minimum), parse(&range.maximum)) {
        (Some(min), Some(max)) => compare(version, &min).is_ge() && compare(version, &max).is_le(),
        _ => false,
    }
}

fn dotted(version: &[u64]) -> String {
    let parts: Vec<_> = version.iter().map(u64::to_string).collect();
    parts.join(".")
}

fn range_text(range: Option<&VersionRange>) -> String {
    match range {
        None => "(none tested)".into(),
        Some(r) if r.minimum == r.maximum => r.minimum.clone(),
        Some(r) => format!("{} to {}", r.minimum, r.maximum),
    }
}

fn unavailable_text(reason: UnavailableReason) -> &'static str {
    match reason {
        UnavailableReason::Timeout => "version query timed out",
        UnavailableReason::UnreadableManifest => "manifest unreadable",
        UnavailableReason::VersionQueryFailed => "version query failed",
        UnavailableReason::ProjectScopeNotRequested => "project scope not requested",
    }
}

/// Whether the descriptor declares a contract-tested `command.rewrite` on an
/// event path it rewrites: the only thing that can make a vendor Rewrite.
pub fn rewrite_declared(record: &VendorRecord) -> bool {
    let d = &record.descriptor;
    d.capabilities.iter().any(|c| {
        c.name == AdapterCapability::CommandRewrite && c.status >= CapabilityStatus::ContractTest
    }) && d
        .event_paths
        .iter()
        .any(|e| e.enforcement == Enforcement::Rewrite)
}

/// Whether the served descriptor declares an ARC adapter.
pub fn has_adapter(record: &VendorRecord) -> bool {
    record.descriptor.adapter_version.is_some()
}

/// The mode and reason the contract gives this record's descriptor and
/// detections.
pub fn expected(record: &VendorRecord) -> (CoverageMode, String) {
    let observe = |reason: String| (CoverageMode::Observe, reason);
    let d = &record.descriptor;
    if d.adapter_version.is_none() {
        return observe(NO_ADAPTER_REASON.into());
    }
    let tested = range_text(d.supported_host_versions.as_ref());
    let unreadable = record.detections.iter().find_map(|d| match d {
        Detection::Unavailable { reason, .. }
            if *reason != UnavailableReason::ProjectScopeNotRequested =>
        {
            Some(*reason)
        }
        _ => None,
    });
    if let Some(reason) = unreadable {
        return observe(format!(
            "installed version not observed ({}); tested range {tested}",
            unavailable_text(reason)
        ));
    }
    let installed: Vec<&str> = record
        .detections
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
    let mut shown = Vec::new();
    for reported in installed {
        let Some(version) = parse(reported) else {
            return observe(format!(
                "installed version is not comparable; tested range {tested}"
            ));
        };
        let in_range = d
            .supported_host_versions
            .as_ref()
            .is_some_and(|range| inside(&version, range));
        if !in_range {
            return observe(format!(
                "version {} is outside tested range {tested}",
                dotted(&version)
            ));
        }
        shown.push(dotted(&version));
    }
    let shown = shown.join(", ");
    if rewrite_declared(record) {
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

/// The mode as the human output prints it after `Coverage: `.
pub fn mode_label(mode: CoverageMode) -> &'static str {
    match mode {
        CoverageMode::Managed => "Managed",
        CoverageMode::Rewrite => "Rewrite",
        CoverageMode::Guard => "Guard",
        CoverageMode::Observe => "Observe",
    }
}

/// Vendors whose documented surface offers no command replacement (SRS §5.3
/// L369, L371, L373): whatever adapter they gain, none may be Rewrite.
pub const NO_REWRITE_VENDORS: [arc_ipc::plugins::VendorId; 3] = [
    arc_ipc::plugins::VendorId::Kiro,
    arc_ipc::plugins::VendorId::CommandCode,
    arc_ipc::plugins::VendorId::DeepseekHarness,
];

/// AT-PLG-04 item 6 for one served record: never Managed; resolved exactly
/// as the contract resolves its descriptor and detections; and a vendor
/// with no documented command replacement never declares or serves Rewrite.
pub fn assert_served_resolution(record: &VendorRecord) {
    let id = record.descriptor.vendor_id;
    let (mode, reason) = expected(record);
    assert_eq!(
        (record.mode, record.mode_reason.as_str()),
        (mode, reason.as_str()),
        "{id:?}: {record:?}"
    );
    assert_ne!(record.mode, CoverageMode::Managed, "{id:?}");
    if NO_REWRITE_VENDORS.contains(&id) {
        assert!(!rewrite_declared(record), "{id:?} declares a rewrite");
        assert!(
            !record
                .descriptor
                .capabilities
                .iter()
                .any(|c| c.name == AdapterCapability::CommandRewrite),
            "{id:?}"
        );
        assert!(
            matches!(record.mode, CoverageMode::Observe | CoverageMode::Guard),
            "{id:?} served {:?}",
            record.mode
        );
    }
}
