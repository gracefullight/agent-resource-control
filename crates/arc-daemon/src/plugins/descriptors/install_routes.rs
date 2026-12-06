//! Phase 5 (G-10, R-017; SRS L146, L3398, §5.7 L476-L486): each vendor's
//! ordered install routes (`arc_ipc::plugins::InstallRoute`), primary first.
//! Every descriptor carries ARC's maintained local fallback
//! `arcctl plugins install <vendor>` and, only where the vendor's official
//! documentation offers one, a marketplace or catalogue search/install
//! route with that page as `citation_url`. A vendor without a usable
//! marketplace for ARC's adapter shows the local fallback as primary. ARC
//! has submitted no listing anywhere, so every route is `not_submitted`.
//! The routes are served only in the `plugins.catalogue.info.v1` reply.
//!
//! Sources (oma-search, native web route, official pages read 2026-12-06):
//! - Claude Code: code.claude.com/docs/en/discover-plugins and
//!   /plugins/anthropic-marketplaces ("search the full catalog on Claude
//!   Marketplace", claude.com/marketplace/plugins; `/plugin install`).
//!   Primary: ARC generates a Claude Code plugin package.
//! - Codex: learn.chatgpt.com/docs/plugins ("run codex, then /plugins to
//!   open the plugin browser"). Local primary: ARC's PreToolUse control is
//!   a separately trusted local integration (SRS L477).
//! - Cursor: cursor.com/marketplace, documented at cursor.com/docs/plugins
//!   ("discover and install" plugins). Local primary: ARC's Cursor adapter
//!   is a hook file, not a marketplace plugin.
//! - Antigravity: antigravity.google/docs/marketplace ("Customizations >
//!   Marketplace", `agy plugin install`). Primary: ARC generates an
//!   Antigravity plugin package.
//! - Grok Build: the plugin guide names only user-configured marketplace
//!   sources and no official catalogue, so no route is claimed.
//! - Kiro: kiro.dev/registry, documented at kiro.dev/docs/powers ("browse
//!   curated powers ... install them with one click"). Local primary: Kiro
//!   hooks are local files, not registry entries.
//! - Qwen Code: the extension introduction names the Gemini CLI extension
//!   gallery (`/extensions explore Gemini`), a catalogue Qwen does not run.
//!   Local primary.
//! - DeepSeek Harness: the repository README asks plugins to carry the
//!   `dsh-plugin` topic for discoverability (a catalogue, no install
//!   command). Local primary.
//! - Pi: docs.pi.dev/latest/packages ("the pi-package keyword makes an npm
//!   package eligible for discovery in the Pi package gallery",
//!   pi.dev/packages; SRS L482). Primary: ARC generates a Pi package.
//! - Command Code: its docs show plugins installed from a local path only;
//!   no marketplace is claimed (SRS §5.7 L483).
//! - OpenCode: its docs install plugins from npm, git or a directory; the
//!   ecosystem page is a community list, not a catalogue. Local primary.
use arc_ipc::plugins::{
    InstallRoute, InstallRouteKind, ListingStatus, VendorId, LOCAL_INSTALL_PREFIX,
};

/// The 11 catalogue vendors that carry install routes, by wire id, in
/// catalogue order: three in `adapters.rs`, eight in `vendors/`.
pub(crate) const VENDOR_IDS: [&str; 11] = [
    "claude-code",
    "codex",
    "cursor",
    "antigravity",
    "grok-build",
    "kiro",
    "qwen-code",
    "deepseek-harness",
    "pi",
    "command-code",
    "opencode",
];

/// A vendor's official route: kind, search/install URL, citation, and
/// whether it is the primary route.
struct Official {
    kind: InstallRouteKind,
    url: &'static str,
    citation: &'static str,
    primary: bool,
}

const fn official(
    kind: InstallRouteKind,
    url: &'static str,
    citation: &'static str,
    primary: bool,
) -> Option<Official> {
    Some(Official {
        kind,
        url,
        citation,
        primary,
    })
}

/// The cited official route of `vendor`, if its documentation offers one.
fn official_route(vendor: VendorId) -> Option<Official> {
    use InstallRouteKind::{Catalogue, Marketplace};
    match vendor {
        VendorId::ClaudeCode => official(
            Marketplace,
            "https://claude.com/marketplace/plugins",
            "https://code.claude.com/docs/en/discover-plugins",
            true,
        ),
        VendorId::Codex => official(
            Marketplace,
            "https://learn.chatgpt.com/docs/plugins",
            "https://learn.chatgpt.com/docs/plugins",
            false,
        ),
        VendorId::Cursor => official(
            Marketplace,
            "https://cursor.com/marketplace",
            "https://cursor.com/docs/plugins",
            false,
        ),
        VendorId::Antigravity => official(
            Marketplace,
            "https://antigravity.google/docs/marketplace",
            "https://antigravity.google/docs/marketplace",
            true,
        ),
        VendorId::Kiro => official(
            Marketplace,
            "https://kiro.dev/registry/",
            "https://kiro.dev/docs/powers/",
            false,
        ),
        VendorId::QwenCode => official(
            Catalogue,
            "https://geminicli.com/extensions/",
            "https://qwenlm.github.io/qwen-code-docs/en/users/extension/introduction/",
            false,
        ),
        VendorId::DeepseekHarness => official(
            Catalogue,
            "https://github.com/topics/dsh-plugin",
            "https://github.com/deepseek-ai/deepseek-harness",
            false,
        ),
        VendorId::Pi => official(
            Catalogue,
            "https://pi.dev/packages",
            "https://docs.pi.dev/latest/packages",
            true,
        ),
        VendorId::GrokBuild | VendorId::CommandCode | VendorId::Opencode => None,
    }
}

/// The vendor's install routes, primary first.
pub(crate) fn install_routes(vendor: VendorId) -> Vec<InstallRoute> {
    debug_assert!(VENDOR_IDS.contains(&vendor.as_str()));
    let official = official_route(vendor);
    let local_primary = official.as_ref().is_none_or(|route| !route.primary);
    let local = InstallRoute {
        kind: InstallRouteKind::Local,
        primary: local_primary,
        command_or_url: format!("{LOCAL_INSTALL_PREFIX}{}", vendor.as_str()),
        citation_url: None,
        listing_status: ListingStatus::NotSubmitted,
    };
    let Some(route) = official else {
        return vec![local];
    };
    let official = InstallRoute {
        kind: route.kind,
        primary: route.primary,
        command_or_url: route.url.into(),
        citation_url: Some(route.citation.into()),
        listing_status: ListingStatus::NotSubmitted,
    };
    if route.primary {
        vec![official, local]
    } else {
        vec![local, official]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// G-10 and R-017 over the Rust catalogue: the 11 ids are exactly the
    /// catalogue; each descriptor with its routes validates; the local
    /// fallback names the vendor; exactly one route is primary and it comes
    /// first; nothing claims a listing; Command Code claims no marketplace;
    /// the marketplace-primary vendors are exactly Claude Code, Antigravity
    /// and Pi.
    #[test]
    fn every_vendor_has_a_local_fallback_and_cited_official_routes_only() {
        let ids: Vec<&str> = VendorId::ALL.iter().map(|v| v.as_str()).collect();
        assert_eq!(ids, VENDOR_IDS);
        let mut marketplace_primary = Vec::new();
        for vendor in VendorId::ALL {
            let routes = install_routes(vendor);
            let mut descriptor = super::super::descriptor(vendor);
            descriptor.install_routes = routes.clone();
            assert!(descriptor.is_valid(), "{vendor:?}: {routes:?}");
            assert!(routes[0].primary, "{vendor:?}");
            assert_eq!(routes.iter().filter(|r| r.primary).count(), 1);
            let local: Vec<_> = routes
                .iter()
                .filter(|r| r.kind == InstallRouteKind::Local)
                .collect();
            assert_eq!(local.len(), 1, "{vendor:?}");
            assert_eq!(
                local[0].command_or_url,
                format!("arcctl plugins install {}", vendor.as_str())
            );
            for route in &routes {
                assert_eq!(route.listing_status, ListingStatus::NotSubmitted);
                if route.kind != InstallRouteKind::Local {
                    assert!(route
                        .citation_url
                        .as_deref()
                        .is_some_and(|c| c.starts_with("https://")));
                }
            }
            if routes[0].kind != InstallRouteKind::Local {
                marketplace_primary.push(vendor);
            }
        }
        assert_eq!(
            marketplace_primary,
            [VendorId::ClaudeCode, VendorId::Antigravity, VendorId::Pi]
        );
        assert_eq!(install_routes(VendorId::CommandCode).len(), 1);
    }
}
