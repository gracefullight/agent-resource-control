//! Lane B (switch-catalogue): effects of `startup.daemon`,
//! `startup.desktop` and `meter.enabled` (SRS 15.5 L2127, L2151-L2152;
//! §15.7 L2184 rollback).
//!
//! `startup.*`: [`before_commit`] runs `launchctl disable|enable
//! gui/<uid>/<label>` (`dev.arc.daemon` or `dev.arc.desktop`) through the
//! configured launchctl (`arc_platform::launchctl::configured()`, from the
//! daemon's `ARC_LAUNCHCTL`), before the compare-and-set. A refusal keeps
//! the stored switch unchanged and returns its cause:
//! `LoginItemUnavailable` when the login item's plist is not installed
//! under HOME or launchctl cannot be started, `LoginItemRefused` when
//! launchctl ran and failed (or did not answer within its bound).
//! [`compensate`] issues the opposite call when nothing was committed.
//! disable/enable only change whether launchd loads the item at the next
//! login; they never stop the running daemon or app (launchctl(1)), and no
//! effect here signals a job.
//!
//! `meter.enabled` has no pre-commit effect: the Meter writers read the
//! committed switch on every pass (`db_worker::resource_samples`,
//! `db_worker::job_meter`, `arc_storage::rollup`,
//! `arc_storage::learning::observe`), so OFF pauses recording at the next
//! sample and ON resumes it at the next sample.
use arc_ipc::{
    governor::{GovernorRejectionReason, GovernorSwitchKey},
    setup::login_items::plist_path,
};
use arc_platform::launchctl::{self, Refused};
use rusqlite::Connection;
use std::path::PathBuf;

fn label(key: GovernorSwitchKey) -> Option<&'static str> {
    match key {
        GovernorSwitchKey::StartupDaemon => Some(launchctl::DAEMON_LABEL),
        GovernorSwitchKey::StartupDesktop => Some(launchctl::DESKTOP_LABEL),
        _ => None,
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

fn uid() -> u32 {
    // SAFETY: geteuid has no preconditions or side effects.
    unsafe { libc::geteuid() }
}

fn call(label: &str, enabled: bool) -> Result<(), GovernorRejectionReason> {
    let Ok(path) = launchctl::configured() else {
        return Err(GovernorRejectionReason::LoginItemUnavailable);
    };
    let result = if enabled {
        launchctl::enable(&path, uid(), label)
    } else {
        launchctl::disable(&path, uid(), label)
    };
    result.map_err(|refused: Refused| {
        eprintln!("arc-daemon: login item {label}: {}", refused.sentence());
        if refused.unavailable {
            GovernorRejectionReason::LoginItemUnavailable
        } else {
            GovernorRejectionReason::LoginItemRefused
        }
    })
}

pub(super) fn before_commit(
    key: GovernorSwitchKey,
    enabled: bool,
) -> Result<(), GovernorRejectionReason> {
    let Some(label) = label(key) else {
        return Ok(());
    };
    let installed = home().is_some_and(|home| plist_path(&home, label).is_file());
    if !installed {
        return Err(GovernorRejectionReason::LoginItemUnavailable);
    }
    call(label, enabled)
}

pub(super) fn after_commit(_connection: &Connection, _key: GovernorSwitchKey, _enabled: bool) {}

pub(super) fn compensate(key: GovernorSwitchKey, enabled: bool) {
    if let Some(label) = label(key) {
        // Best effort: restore launchd's state to the unchanged switch.
        let _ = call(label, !enabled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_startup_keys_have_a_login_item() {
        assert_eq!(
            label(GovernorSwitchKey::StartupDaemon),
            Some("dev.arc.daemon")
        );
        assert_eq!(
            label(GovernorSwitchKey::StartupDesktop),
            Some("dev.arc.desktop")
        );
        for key in [
            GovernorSwitchKey::MeterEnabled,
            GovernorSwitchKey::TrafficEnabled,
            GovernorSwitchKey::CleanupNotifications,
        ] {
            assert_eq!(label(key), None);
            assert_eq!(before_commit(key, false), Ok(()));
        }
    }
}
