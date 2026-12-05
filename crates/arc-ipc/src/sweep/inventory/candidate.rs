//! Candidate owners (SWP-024; phase-3-closeout contract, wave 1).
//!
//! A resource that births of several tracked sessions resolve to the same
//! canonical identity is one `resource_objects` row with one
//! `resource_leases` row per owner session. [`CandidateOwner`] is one of
//! those owners as `sweep.scan` and `sweep.inventory` report it: the
//! session's vendor (absent for a direct `arcctl exec` run), the lease
//! holder (the opaque session key, else the job id) and the lease state.
//! The daemon fills it from the leases and births (Lane A), listing at most
//! [`MAX_LISTED_OWNERS`] per entry (ACTIVE owners first), and [`fit_owners`]
//! lists fewer when a reply would otherwise exceed `MAX_RESULT_BYTES`.
use super::InventoryEntry;
use crate::{jobs::usage::Vendor, sweep::MAX_RESULT_BYTES};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// At most this many owners are listed on one candidate.
pub const MAX_OWNERS: usize = 16;
/// At most this many owners the daemon lists per entry.
pub const MAX_LISTED_OWNERS: usize = 8;
/// The bound of a lease holder's text.
pub const MAX_SESSION_ID_BYTES: usize = 128;

/// `resource_leases.state` of one owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LeaseState {
    /// The owner session still holds the resource.
    Active,
    /// The owner session ended; its lease was released and audited.
    Ended,
}

/// One owner session of a candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandidateOwner {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<Vendor>,
    /// The lease holder: the 64-hex session key, else the job id.
    pub session_id: String,
    pub lease_state: LeaseState,
}

/// Owners are listed only on an ownership-proven kind, bounded, with
/// printable holders and no holder twice.
pub fn valid_owners(kind: super::SweepKind, owners: &[CandidateOwner]) -> bool {
    let mut seen = HashSet::new();
    owners.is_empty()
        || (kind.is_owned()
            && owners.len() <= MAX_OWNERS
            && owners.iter().all(|owner| {
                !owner.session_id.is_empty()
                    && owner.session_id.len() <= MAX_SESSION_ID_BYTES
                    && owner.session_id.bytes().all(|b| b.is_ascii_graphic())
                    && seen.insert(owner.session_id.as_str())
            }))
}

/// Keep a reply's listed owners inside `MAX_RESULT_BYTES`: at most
/// [`MAX_LISTED_OWNERS`] per entry, and the same smaller number on every
/// entry when the reply would not fit (none at worst). The owners stay
/// recorded; only the listing is shortened.
pub fn fit_owners<T: Serialize>(result: &mut T, entries: fn(&mut T) -> &mut [InventoryEntry]) {
    for cap in (0..=MAX_LISTED_OWNERS).rev() {
        entries(result)
            .iter_mut()
            .for_each(|entry| entry.owners.truncate(cap));
        let fits = serde_json::to_vec(&*result).is_ok_and(|bytes| bytes.len() <= MAX_RESULT_BYTES);
        if fits {
            return;
        }
    }
}
