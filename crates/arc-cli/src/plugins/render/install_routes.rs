//! Phase 5 (G-10, R-017; Lane B): the install-route lines of each vendor
//! section in `arcctl plugins list`, in the desktop Plugins view's order
//! and wording.
use arc_ipc::plugins::{InstallRoute, InstallRouteKind, ListingStatus};
use std::fmt::Write;

/// One install route, primary first, in the desktop
/// view's wording: the kind, the command or search/install URL, the
/// official documentation it is cited from, and ARC's listing status.
pub(super) fn route_line(route: &InstallRoute) -> (&'static str, String) {
    let kind = match route.kind {
        InstallRouteKind::Marketplace => "Marketplace",
        InstallRouteKind::Catalogue => "Catalogue",
        InstallRouteKind::Local => "Local fallback",
    };
    let listing = match route.listing_status {
        ListingStatus::NotSubmitted => "ARC listing not submitted",
        ListingStatus::Submitted => "ARC listing submitted",
        ListingStatus::Listed => "ARC listed",
    };
    let mut value = format!("{kind} · {}", route.command_or_url);
    if let Some(citation) = &route.citation_url {
        let _ = write!(value, " · docs {citation}");
    }
    let _ = write!(value, " · {listing}");
    let label = if route.primary {
        "Install route (primary)"
    } else {
        "Install route"
    };
    (label, value)
}

#[cfg(test)]
mod tests {
    /// G-10 and R-017 in the text render: every vendor section lists its
    /// install routes, primary first; the local fallback names the vendor;
    /// a cited route shows its official docs; nothing claims a listing.
    #[test]
    fn install_routes_render_primary_first_in_each_vendor_section() {
        let text = include_str!(
            "../../../../arc-daemon/tests/plugins_descriptors/catalogue-info-cases.json"
        );
        let value: serde_json::Value = serde_json::from_str(text).unwrap();
        let report = arc_ipc::plugins::decode_report(&value["cases"]["not_discovered"]).unwrap();
        let human = crate::plugins::render::render(&report);
        for record in &report.vendors {
            let text = crate::plugins::render::tests::section(&human, record);
            let id = record.descriptor.vendor_id.as_str();
            assert!(
                text.contains(&format!(
                    "Local fallback · arcctl plugins install {id} · ARC listing not submitted"
                )),
                "{text}"
            );
            assert_eq!(
                text.matches("Install route (primary): ").count(),
                1,
                "{text}"
            );
            assert!(!text.contains("ARC listed") && !text.contains("listing submitted"));
        }
        let claude = crate::plugins::render::tests::section(&human, &report.vendors[0]);
        assert!(claude.contains(
            "    Install route (primary): Marketplace · https://claude.com/marketplace/plugins · docs https://code.claude.com/docs/en/discover-plugins · ARC listing not submitted\n"
        ), "{claude}");
        let command_code = crate::plugins::render::tests::section(&human, &report.vendors[9]);
        assert!(command_code.contains(
            "    Install route (primary): Local fallback · arcctl plugins install command-code · ARC listing not submitted\n"
        ), "{command_code}");
        assert!(!command_code.contains("Marketplace ·"), "{command_code}");
    }
}
