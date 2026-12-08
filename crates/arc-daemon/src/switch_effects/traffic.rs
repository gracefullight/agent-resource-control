//! Lane A (switch-catalogue): effects of `traffic.enabled` and
//! `traffic.detect_*`. Wave 1: no effect. Admission and detection read the
//! committed switch where they decide; an OFF change never signals or
//! terminates a running job and never releases an existing permit.
use arc_ipc::governor::{GovernorRejectionReason, GovernorSwitchKey};
use rusqlite::Connection;

pub(super) fn before_commit(
    _key: GovernorSwitchKey,
    _enabled: bool,
) -> Result<(), GovernorRejectionReason> {
    Ok(())
}

pub(super) fn after_commit(_connection: &Connection, _key: GovernorSwitchKey, _enabled: bool) {}

pub(super) fn compensate(_key: GovernorSwitchKey, _enabled: bool) {}
