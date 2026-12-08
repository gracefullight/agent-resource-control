//! Lane C (switch-catalogue): effects of `notifications.cleanup`. Turning
//! the switch ON or OFF has no effect of its own: it signals, stops or
//! deletes nothing. Each GC pass reads the committed switch in the writer
//! transaction that would record its cleanup summary
//! (`sweep::summary`, `arc_storage::cleanup_summary::record_pass`), so a
//! change applies from the next pass; `gc.*` counters update either way.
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
