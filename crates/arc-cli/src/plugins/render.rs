//! Lane B: human rendering of the catalogue record (SRS §15.8). Vendors are
//! grouped Discovered / Not discovered; the coverage mode and its reason come
//! from Rust unchanged; each unobserved field reads "Unavailable · not
//! observed by ARC". Labels are plain text and the raw §5.3 status stays
//! secondary (and verbatim in `--json`). An event path never shows a grade
//! above the vendor's resolved mode, so a downgraded vendor never shows
//! Rewrite or Managed. The desktop Plugins view uses the same wording.
use arc_ipc::plugins::{
    AdapterCapability, CapabilityStatus, CatalogueInfo, CoverageMode, Detection, Enforcement,
    Observation, OsName, PluginCatalogueReport, Scope, UnavailableReason, VendorRecord,
};
use std::fmt::Write;

pub(super) const UNAVAILABLE: &str = "Unavailable · not observed by ARC";
pub(super) const HELP: &str =
    "Detection reads documented install locations; it never changes vendor settings.";

fn mode(mode: CoverageMode) -> &'static str {
    match mode {
        CoverageMode::Managed => "Managed",
        CoverageMode::Rewrite => "Rewrite",
        CoverageMode::Guard => "Guard",
        CoverageMode::Observe => "Observe",
    }
}

fn rank(mode: CoverageMode) -> u8 {
    match mode {
        CoverageMode::Observe => 0,
        CoverageMode::Guard => 1,
        CoverageMode::Rewrite => 2,
        CoverageMode::Managed => 3,
    }
}

/// The grade shown for one event path: never above the resolved mode.
pub(super) fn path_grade(enforcement: Enforcement, resolved: CoverageMode) -> &'static str {
    let declared = match enforcement {
        Enforcement::Unsupported => return "Unsupported",
        Enforcement::Excluded => return "Excluded",
        Enforcement::Managed => CoverageMode::Managed,
        Enforcement::Rewrite => CoverageMode::Rewrite,
        Enforcement::Guard => CoverageMode::Guard,
        Enforcement::Observe => CoverageMode::Observe,
    };
    mode(if rank(declared) > rank(resolved) {
        resolved
    } else {
        declared
    })
}

fn capability(name: AdapterCapability) -> &'static str {
    use AdapterCapability::*;
    match name {
        SessionOpen => "Session start",
        SessionHeartbeat => "Session heartbeat",
        SessionClose => "Session end",
        ToolPre => "Before a tool runs",
        ToolPost => "After a tool runs",
        CommandRewrite => "Command replacement",
        CommandBlock => "Command blocking",
        ManagedExec => "ARC launcher",
        ProcessOwner => "Process ownership",
        BrowserOwner => "Browser ownership",
        WorktreeOwner => "Worktree ownership",
        ConversationInventory => "Conversation inventory",
        ConversationDelete => "Conversation deletion",
    }
}

fn status(status: CapabilityStatus) -> (&'static str, &'static str) {
    match status {
        CapabilityStatus::Documented => (
            "Documented by vendor · not implemented by ARC",
            "documented",
        ),
        CapabilityStatus::ContractTest => ("Tested by ARC (contract)", "contract-test"),
        CapabilityStatus::RuntimeSmoke => ("Tested by ARC (runtime smoke)", "runtime-smoke"),
        CapabilityStatus::IntegrationPass => ("Tested by ARC (integration)", "integration-pass"),
        CapabilityStatus::ReleaseEligible => ("Release eligible", "release-eligible"),
    }
}

fn scope(scope: Scope) -> &'static str {
    match scope {
        Scope::Global => "Global",
        Scope::User => "User",
        Scope::Project => "Project",
    }
}

fn unavailable(reason: UnavailableReason) -> &'static str {
    match reason {
        UnavailableReason::Timeout => "version query timed out",
        UnavailableReason::UnreadableManifest => "manifest unreadable",
        UnavailableReason::VersionQueryFailed => "version query failed",
        UnavailableReason::ProjectScopeNotRequested => "project scope not requested",
    }
}

fn detection(detection: &Detection) -> String {
    match detection {
        Detection::NotInstalled { scope: s } => format!("{}: Not installed", scope(*s)),
        Detection::Installed {
            scope: s,
            version,
            location,
        } => format!("{}: Installed · version {version} · {location}", scope(*s)),
        Detection::Unavailable { scope: s, reason } => {
            format!(
                "{}: Detection unavailable · {}",
                scope(*s),
                unavailable(*reason)
            )
        }
    }
}

/// Found in some scope: installed, or present but its version unreadable.
pub(super) fn discovered(record: &VendorRecord) -> bool {
    record.detections.iter().any(|d| match d {
        Detection::Installed { .. } => true,
        Detection::Unavailable { reason, .. } => {
            *reason != UnavailableReason::ProjectScopeNotRequested
        }
        Detection::NotInstalled { .. } => false,
    })
}

fn observation<T>(value: &Observation<T>, show: impl Fn(&T) -> String) -> String {
    match value {
        Observation::Observed { value } => show(value),
        Observation::Unavailable { reason } => format!("Unavailable · {reason}"),
    }
}

fn flag(value: &bool) -> String {
    if *value { "Yes" } else { "No" }.into()
}

/// VND-011: the plain OS names the desktop Plugins view also shows.
fn os_list(values: &[OsName], empty: &str) -> String {
    if values.is_empty() {
        return empty.into();
    }
    values
        .iter()
        .map(|os| match os {
            OsName::Macos => "macOS",
            OsName::Linux => "Linux",
            OsName::Windows => "Windows",
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Catalogue information lines (Lane C), in the desktop view's order and
/// wording; the vendor-documented OS is kept apart from ARC's tested OS.
pub(super) fn info_lines(info: &CatalogueInfo) -> [(&'static str, String); 5] {
    [
        ("Summary", info.summary.clone()),
        (
            "Vendor runs on",
            os_list(&info.vendor_os, "Not documented by the vendor"),
        ),
        (
            "ARC tested on",
            os_list(&info.arc_tested_os, "Not tested by ARC"),
        ),
        ("Permissions", info.permission_description.clone()),
        ("Next step", info.call_to_action.text.clone()),
    ]
}

mod install_routes;
use install_routes::route_line;

fn vendor(out: &mut String, record: &VendorRecord) {
    let d = &record.descriptor;
    let _ = writeln!(out, "  {} ({})", d.display_name, d.vendor_id.as_str());
    let _ = writeln!(
        out,
        "    Coverage: {} · {}",
        mode(record.mode),
        record.mode_reason
    );
    if record.detections.is_empty() {
        let _ = writeln!(out, "    Install: no documented location checked");
    }
    for entry in &record.detections {
        let _ = writeln!(out, "    Install: {}", detection(entry));
    }
    let rows = [
        ("Enabled", observation(&record.enabled, flag)),
        ("Connected", observation(&record.connected, flag)),
        (
            "Local hook supported",
            observation(&record.local_hook_supported, flag),
        ),
        (
            "Marketplace link",
            d.marketplace_link.as_ref().map_or(UNAVAILABLE.into(), |l| {
                format!("{} · source {}", l.url, l.source)
            }),
        ),
        (
            "Adapter version",
            d.adapter_version.clone().unwrap_or(UNAVAILABLE.into()),
        ),
        (
            "Policy coverage",
            observation(&record.policy_coverage, String::clone),
        ),
        (
            "Tested host versions",
            d.supported_host_versions
                .as_ref()
                .map_or(UNAVAILABLE.into(), |r| {
                    if r.minimum == r.maximum {
                        r.minimum.clone()
                    } else {
                        format!("{} to {}", r.minimum, r.maximum)
                    }
                }),
        ),
    ];
    for (label, value) in rows {
        let _ = writeln!(out, "    {label}: {value}");
    }
    for (label, value) in d.info.iter().flat_map(info_lines) {
        let _ = writeln!(out, "    {label}: {value}");
    }
    for (label, value) in d.install_routes.iter().map(route_line) {
        let _ = writeln!(out, "    {label}: {value}");
    }
    for c in &d.capabilities {
        let (plain, raw) = status(c.status);
        let _ = writeln!(
            out,
            "    Capability: {} · {plain} ({raw})",
            capability(c.name)
        );
    }
    for e in &d.event_paths {
        let _ = writeln!(
            out,
            "    Event {}: {}",
            e.event,
            path_grade(e.enforcement, record.mode)
        );
    }
}

pub(super) fn render(report: &PluginCatalogueReport) -> String {
    let mut out = format!("{HELP}\n");
    let (found, missing): (Vec<_>, Vec<_>) = report.vendors.iter().partition(|r| discovered(r));
    for (heading, group) in [("Discovered", found), ("Not discovered", missing)] {
        let _ = writeln!(out, "\n{heading} ({})", group.len());
        if group.is_empty() {
            let _ = writeln!(out, "  None");
        }
        for record in group {
            vendor(&mut out, record);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::plugins::{decode_report, VendorId};

    /// The Rust-generated cases the daemon, CLI and desktop tests share.
    fn case(name: &str) -> PluginCatalogueReport {
        let text =
            include_str!("../../../arc-daemon/tests/plugins_descriptors/catalogue-cases.json");
        let value: serde_json::Value = serde_json::from_str(text).unwrap();
        decode_report(&value["cases"][name]).unwrap()
    }

    pub(super) fn section(human: &str, record: &VendorRecord) -> String {
        let d = &record.descriptor;
        let heading = format!("  {} ({})", d.display_name, d.vendor_id.as_str());
        let mut lines = human.lines().skip_while(|line| *line != heading);
        let first = lines.next().unwrap_or_else(|| panic!("{heading}"));
        std::iter::once(first)
            .chain(lines.take_while(|line| line.starts_with("    ")))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// AT-PLG-04 items 1-4 and 6 over the Rust cases: every downgraded
    /// vendor shows Observe with its Rust reason and never names Rewrite or
    /// Managed; the recorded in-range versions are the only Rewrite.
    #[test]
    fn downgraded_vendors_render_observe_and_only_tested_versions_render_rewrite() {
        for name in ["not_discovered", "discovered", "in_range"] {
            let report = case(name);
            let human = render(&report);
            assert!(human.starts_with(HELP));
            for record in &report.vendors {
                let text = section(&human, record);
                let lower = text.to_ascii_lowercase();
                assert!(text.contains(&format!(
                    "    Coverage: {} · {}",
                    mode(record.mode),
                    record.mode_reason
                )));
                let tested = name == "in_range"
                    && matches!(record.vendor_id(), VendorId::ClaudeCode | VendorId::Cursor);
                assert_eq!(
                    record.mode == CoverageMode::Rewrite,
                    tested,
                    "{name}\n{text}"
                );
                if tested {
                    assert!(
                        text.contains("    Event PreToolUse: Rewrite")
                            || text.contains("    Event preToolUse: Rewrite")
                    );
                } else {
                    assert!(
                        !lower.contains("rewrite") && !lower.contains("managed"),
                        "{text}"
                    );
                    assert!(text.contains("    Coverage: Observe · "), "{text}");
                }
                assert!(!lower.contains("managed"), "{text}");
            }
        }
    }

    /// SRS §15.8 fields: each unobserved one reads "Unavailable · not
    /// observed by ARC", never No or Disabled; grouping and scope lines.
    #[test]
    fn plugins_fields_and_groups_render_as_observed() {
        let report = case("discovered");
        let human = render(&report);
        assert!(human.contains("\nDiscovered (9)\n"), "{human}");
        assert!(human.contains("\nNot discovered (2)\n"), "{human}");
        let claude = section(&human, &report.vendors[0]);
        for line in [
            "    Install: Global: Not installed",
            "    Install: User: Installed · version 3.0.0 (Claude Code) · /fixture/home/.local/bin/claude",
            "    Install: Project: Detection unavailable · project scope not requested",
            "    Adapter version: 1",
            "    Tested host versions: 2.1.327",
            "    Capability: Before a tool runs · Tested by ARC (contract) (contract-test)",
            "    Capability: After a tool runs · Documented by vendor · not implemented by ARC (documented)",
            "    Event PreToolUse: Observe",
            "    Event PostToolUse: Unsupported",
        ] {
            assert!(claude.contains(line), "{line}\n{claude}");
        }
        for record in &report.vendors {
            let text = section(&human, record);
            for label in [
                "Enabled",
                "Connected",
                "Local hook supported",
                "Marketplace link",
                "Policy coverage",
            ] {
                assert!(
                    text.contains(&format!("    {label}: {UNAVAILABLE}")),
                    "{text}"
                );
            }
            assert!(
                !text.contains(": No\n") && !text.contains("Disabled"),
                "{text}"
            );
        }
        let antigravity = section(&human, &report.vendors[3]);
        assert!(antigravity
            .contains("    Install: User: Detection unavailable · version query timed out"));
        // A phase-2 adapter: adapter version 1, no tested range, and its
        // proven paths shown no higher than the resolved Observe.
        assert!(
            antigravity.contains("    Adapter version: 1"),
            "{antigravity}"
        );
        assert!(
            antigravity.contains("    Event PreToolUse: Observe"),
            "{antigravity}"
        );
        let deepseek = section(&human, &report.vendors[7]);
        assert!(deepseek.contains("    Install: no documented location checked"));
        assert!(
            deepseek.contains("    Event tools/pre-execute: Observe"),
            "{deepseek}"
        );
    }

    /// VND-011 item 1 in the text render: each vendor section shows its
    /// catalogue information with the desktop view's labels; every vendor
    /// now has an adapter and shows its exact install command, with
    /// ARC-tested macOS only where the vendor's page names macOS.
    #[test]
    fn catalogue_info_renders_in_each_vendor_section() {
        let text =
            include_str!("../../../arc-daemon/tests/plugins_descriptors/catalogue-info-cases.json");
        let value: serde_json::Value = serde_json::from_str(text).unwrap();
        let report = decode_report(&value["cases"]["not_discovered"]).unwrap();
        let human = render(&report);
        for record in &report.vendors {
            let text = section(&human, record);
            let info = record.descriptor.info.as_ref().expect("info case");
            for (label, value) in info_lines(info) {
                assert!(
                    text.contains(&format!("    {label}: {value}\n"))
                        || text.ends_with(&format!("    {label}: {value}")),
                    "{label}\n{text}"
                );
            }
        }
        let claude = section(&human, &report.vendors[0]);
        assert!(claude.contains("    Next step: arcctl hooks install claude --scope user"));
        assert!(claude.contains("    ARC tested on: macOS\n"));
        assert!(claude.contains("    Vendor runs on: macOS, Linux, Windows\n"));
        let codex = section(&human, &report.vendors[1]);
        assert!(codex.contains("    Vendor runs on: macOS, Linux\n"));
        let grok = section(&human, &report.vendors[4]);
        assert!(grok.contains("    Vendor runs on: Not documented by the vendor\n"));
        assert!(grok.contains("    ARC tested on: Not tested by ARC\n"));
        assert!(
            grok.contains("    Next step: arcctl hooks install grok-build --scope user"),
            "{grok}"
        );
        assert!(!grok.contains("No ARC adapter"), "{grok}");
    }

    #[test]
    fn an_event_path_never_shows_a_grade_above_the_resolved_mode() {
        use CoverageMode::*;
        assert_eq!(path_grade(Enforcement::Rewrite, Observe), "Observe");
        assert_eq!(path_grade(Enforcement::Managed, Guard), "Guard");
        assert_eq!(path_grade(Enforcement::Rewrite, Rewrite), "Rewrite");
        assert_eq!(path_grade(Enforcement::Observe, Rewrite), "Observe");
        assert_eq!(path_grade(Enforcement::Unsupported, Rewrite), "Unsupported");
        assert_eq!(path_grade(Enforcement::Excluded, Observe), "Excluded");
    }

    #[test]
    fn plain_capability_labels_never_name_a_coverage_mode() {
        for name in [
            AdapterCapability::CommandRewrite,
            AdapterCapability::ManagedExec,
        ] {
            let label = capability(name).to_ascii_lowercase();
            assert!(
                !label.contains("rewrite") && !label.contains("managed"),
                "{label}"
            );
        }
    }
}
