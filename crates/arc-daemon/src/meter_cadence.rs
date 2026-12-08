//! The one post-publication hook of the daemon's Meter
//! (`arc_meter::MeterWorker::set_sample_hook` holds a single slot).
//!
//! After each Meter publication, on the Meter thread and never on a request
//! path or under the SQLite writer, the hook runs the existing job
//! process-tree sampler (`job_process_meter`) and then lane A's native
//! attribution scan (`process_attribution`), in that order, on the same
//! adaptive cadence: slow when idle (SRS 10.7). Each keeps its own state and
//! its own bounded pass budget; neither replaces the other.
//!
//! The daemon's own Meter receives [`hook`] before its thread's first native
//! sample (`crate::meter::start`). Installing it afterwards raced that sample:
//! when the sample won, publication 1 ran no hook and the first job-tree
//! sample and attribution baseline waited one idle cadence (15 s), depending
//! on host speed. A supplied Meter is already running, so [`bind`] installs
//! the same hook on it.
use super::{job_process_meter, process_attribution};
use crate::db_worker::DbClient;

pub(super) fn hook(client: &DbClient) -> arc_meter::SampleHook {
    let mut job_tree = job_process_meter::sampler(client);
    let mut attribution = process_attribution::sampler(client);
    Box::new(move |snapshot| {
        job_tree(snapshot);
        attribution(snapshot);
    })
}

pub(super) fn bind(meter: &arc_meter::MeterWorker, client: &DbClient) {
    meter.set_sample_hook(hook(client));
}
