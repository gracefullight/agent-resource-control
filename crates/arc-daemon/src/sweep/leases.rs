//! Owner leases of merged resources (SWP-024, NFR-021 item 2; Lane A of the
//! phase-3-closeout contract).
//!
//! - [`listed_owners`] is the owners list `sweep.scan` and `sweep.inventory`
//!   report for one member: every owner session from the resource's birth
//!   leases (`arc_storage::leases::owners`), ACTIVE owners first, each with
//!   its vendor and lease state, at most `MAX_LISTED_OWNERS`.
//! - [`merged`] tells a merged candidate (two or more owner sessions) apart;
//!   a scan lists those in detail.
//! - The restart and per-pass reconciliation of a kind's leases is the
//!   kind's own (`browser::leases`): it re-reads each holder by OS PID and
//!   start time and releases a dead holder's lease through
//!   `arc_storage::leases::release`.
use arc_ipc::{
    jobs::usage::Vendor,
    sweep::inventory::candidate::{
        CandidateOwner, LeaseState, MAX_LISTED_OWNERS, MAX_SESSION_ID_BYTES,
    },
};
use arc_storage::{jobs::JobResult, leases};
use rusqlite::Connection;

fn vendor(text: Option<&str>) -> Option<Vendor> {
    serde_json::from_value(serde_json::Value::String(text?.to_owned())).ok()
}

fn owner(found: leases::Owner) -> Option<CandidateOwner> {
    let holder = found.holder;
    let printable = !holder.is_empty()
        && holder.len() <= MAX_SESSION_ID_BYTES
        && holder.bytes().all(|b| b.is_ascii_graphic());
    printable.then(|| CandidateOwner {
        vendor: vendor(found.vendor.as_deref()),
        session_id: holder,
        lease_state: if found.active {
            LeaseState::Active
        } else {
            LeaseState::Ended
        },
    })
}

/// The owners of the resource a ledger row names, ACTIVE first (each group
/// in lease order), at most `MAX_LISTED_OWNERS`.
pub(crate) fn listed_owners(c: &Connection, ledger_id: &str) -> JobResult<Vec<CandidateOwner>> {
    let mut owners: Vec<CandidateOwner> = leases::owners_of_ledger(c, ledger_id)?
        .into_iter()
        .filter_map(owner)
        .collect();
    owners.sort_by_key(|o| o.lease_state != LeaseState::Active);
    owners.truncate(MAX_LISTED_OWNERS);
    Ok(owners)
}

/// A merged candidate: two or more owner sessions share the resource.
pub(crate) fn merged(owners: &[CandidateOwner]) -> bool {
    owners.len() >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owners_map_vendor_and_state_and_skip_unprintable_holders() {
        let found = |holder: &str, vendor: Option<&str>, active| leases::Owner {
            holder: holder.into(),
            vendor: vendor.map(Into::into),
            active,
        };
        let codex = owner(found(&"b".repeat(64), Some("codex"), true)).unwrap();
        assert_eq!(codex.vendor, Some(Vendor::Codex));
        assert_eq!(codex.lease_state, LeaseState::Active);
        let ended = owner(found("job", Some("not-a-vendor"), false)).unwrap();
        assert_eq!((ended.vendor, ended.lease_state), (None, LeaseState::Ended));
        assert!(owner(found("a b", None, true)).is_none());
        assert!(owner(found(&"x".repeat(MAX_SESSION_ID_BYTES + 1), None, true)).is_none());
        assert!(!merged(std::slice::from_ref(&codex)));
        assert!(merged(&[codex, ended]));
    }
}
