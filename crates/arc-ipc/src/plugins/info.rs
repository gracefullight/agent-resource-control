//! Catalogue information `plugins.catalogue.info.v1` (VND-011 item 1; SRS
//! §5.6 L466). Name is the descriptor's existing `display_name`; the other
//! four fields are this record. They are served inside
//! `plugins.catalogue.v1.list` only to a request that sets
//! `catalogue_info: true`, which a client sends only to a daemon holding
//! [`ADVERTISEMENT`]. The default reply is unchanged, so a protocol-1 peer's
//! closed decoder keeps accepting it.
use serde::{Deserialize, Serialize};

pub const CAPABILITY: &str = "plugins.catalogue.info.v1";
/// Held beside the socket for the daemon lifetime by a daemon that serves it.
pub const ADVERTISEMENT: &str = ".plugins-catalogue-info-v1";
/// Largest summary, permission description or call-to-action text, in bytes.
pub const MAX_INFO_TEXT_BYTES: usize = 512;
/// The prefix of every install-command call to action.
pub const INSTALL_COMMAND_PREFIX: &str = "arcctl hooks install ";

/// An operating system, as the vendor fact table names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum OsName {
    Macos,
    Linux,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CallToActionKind {
    /// ARC's own runnable install command, for a vendor with an ARC adapter.
    InstallCommand,
    /// A plain statement that ARC has no adapter; never an install command.
    NoAdapter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CallToAction {
    pub kind: CallToActionKind,
    pub text: String,
}

/// Per-vendor catalogue information. `vendor_os` is what the vendor
/// documents (vendor fact table); `arc_tested_os` is only where ARC's own
/// adapter has passing tests, and is empty for a vendor without an adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CatalogueInfo {
    pub summary: String,
    pub vendor_os: Vec<OsName>,
    pub arc_tested_os: Vec<OsName>,
    pub permission_description: String,
    pub call_to_action: CallToAction,
}

fn info_text(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_INFO_TEXT_BYTES
        && value.chars().all(|c| !c.is_control())
}

fn unique(values: &[OsName]) -> bool {
    values
        .iter()
        .enumerate()
        .all(|(i, v)| !values[..i].contains(v))
}

impl CatalogueInfo {
    /// `adapter` is whether the descriptor declares an ARC adapter.
    pub fn is_valid(&self, adapter: bool) -> bool {
        let action = &self.call_to_action;
        let install = action.text.starts_with(INSTALL_COMMAND_PREFIX);
        info_text(&self.summary)
            && info_text(&self.permission_description)
            && info_text(&action.text)
            && unique(&self.vendor_os)
            && unique(&self.arc_tested_os)
            && self
                .arc_tested_os
                .iter()
                .all(|os| self.vendor_os.contains(os))
            && match action.kind {
                CallToActionKind::InstallCommand => adapter && install,
                CallToActionKind::NoAdapter => {
                    !adapter && !action.text.contains("arcctl") && self.arc_tested_os.is_empty()
                }
            }
    }
}
