//! Standing advertisements of the Phase 1 meter and policy capabilities.
//!
//! Each capability is its own file beside the socket, write-locked for the
//! supervisor's lifetime exactly like `traffic_fairness_advertisement.rs`, so
//! a client learns it without another request and a protocol-1 peer sees the
//! requests it saw before: `meter.job-tree.v1`, `meter.usage-summary.v1`
//! (also gating the registration usage fields), `meter.snapshot-traffic.v1`,
//! `traffic.decision-history.v1`, `meter.usage-summary.v2` (also gating the
//! registration session digest), `meter.attribution.v1` and
//! `meter.job-footprint.v1`, and `plugins.catalogue.v1`, and Lane C's
//! `client.identity.v1` and `plugins.install.v1` (R-016). A failure only
//! means no client uses it.
//!
//! Whether `meter.attribution.v1` is held is recorded for this daemon's own
//! v2 usage-summary replies, which carry the attribution section only then.
use super::fairness_advertisement::{advertise_named, Advertisement};
use crate::connection::policy_dispatch::usage_summary::ATTRIBUTION_ADVERTISED;
use arc_ipc::{client::identity, meter, plugins::install_record, traffic::decision_history};
use std::{path::Path, sync::atomic::Ordering};

#[path = "plugins_advertisement.rs"]
mod plugins;
#[path = "savings_advertisement.rs"]
mod savings;
#[path = "traffic_scheduling_advertisement.rs"]
mod traffic_scheduling;

pub(super) const NAMES: [&str; 9] = [
    meter::job_tree::ADVERTISEMENT,
    meter::job_tree_quality::ADVERTISEMENT,
    meter::usage::ADVERTISEMENT,
    meter::usage::SNAPSHOT_TRAFFIC_ADVERTISEMENT,
    decision_history::ADVERTISEMENT,
    meter::usage::ADVERTISEMENT_V2,
    meter::usage::CODEX_ADVERTISEMENT,
    meter::attribution::ADVERTISEMENT,
    meter::footprint::ADVERTISEMENT,
];

/// Lane C: the declared client identity and the install-review record.
const TRUST: [&str; 2] = [identity::ADVERTISEMENT, install_record::ADVERTISEMENT];

/// Phase 4 closeout (Lane A): `meter.responsiveness.v1`.
const CLOSEOUT: [&str; 1] = [meter::responsiveness::ADVERTISEMENT];

/// Held until the supervisor returns.
pub(super) fn advertise(socket: &Path) -> Vec<Advertisement> {
    let mut attribution = false;
    let advertisements = NAMES
        .iter()
        .chain(traffic_scheduling::names().iter())
        .chain(savings::names().iter())
        .chain(plugins::names().iter())
        .chain(crate::connection::plugins_dispatch::info_advertisement().iter())
        .chain(crate::connection::plugins_switch_dispatch::advertisement().iter())
        .chain(TRUST.iter())
        .chain(CLOSEOUT.iter())
        .filter_map(|name| {
            let advertisement = advertise_named(socket, name)?;
            attribution |= *name == meter::attribution::ADVERTISEMENT;
            Some(advertisement)
        })
        .collect();
    ATTRIBUTION_ADVERTISED.store(attribution, Ordering::Release);
    advertisements
}
