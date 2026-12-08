//! Login items in `arcctl setup status` (switch-catalogue contract; SRS
//! §7.1-§7.2 L599-L619, §15.5 `startup.daemon` / `startup.desktop`).
//!
//! Two user LaunchAgents, both in `$HOME/Library/LaunchAgents/`:
//! `dev.arc.daemon` (written by `arcctl setup install` with the login
//! service) and `dev.arc.desktop` (switch-catalogue Lane B: written by
//! `setup install` when a desktop app path is configured, removed by
//! `setup uninstall`). `plist_installed` is whether the plist file exists;
//! `null` when HOME is unknown. Lane B may add fields here.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DAEMON_LABEL: &str = "dev.arc.daemon";
pub const DESKTOP_LABEL: &str = "dev.arc.desktop";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginItem {
    pub label: String,
    pub plist_installed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginItems {
    pub daemon: LoginItem,
    pub desktop: LoginItem,
}

/// `$HOME/Library/LaunchAgents/<label>.plist`.
pub fn plist_path(home: &Path, label: &str) -> PathBuf {
    home.join(format!("Library/LaunchAgents/{label}.plist"))
}

impl LoginItems {
    /// The plists under `home` (`None`: HOME unknown, both `null`).
    pub fn observe(home: Option<&Path>) -> Self {
        let item = |label: &str| LoginItem {
            label: label.to_owned(),
            plist_installed: home.map(|home| plist_path(home, label).is_file()),
        };
        Self {
            daemon: item(DAEMON_LABEL),
            desktop: item(DESKTOP_LABEL),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_the_launchctl_helper_and_unknown_home_is_null() {
        let items = LoginItems::observe(None);
        assert_eq!(items.daemon.label, "dev.arc.daemon");
        assert_eq!(items.desktop.label, "dev.arc.desktop");
        assert_eq!(items.daemon.plist_installed, None);
        let items = LoginItems::observe(Some(Path::new("/nonexistent-arc-home")));
        assert_eq!(items.desktop.plist_installed, Some(false));
        assert_eq!(
            plist_path(Path::new("/h"), DESKTOP_LABEL),
            PathBuf::from("/h/Library/LaunchAgents/dev.arc.desktop.plist")
        );
    }
}
