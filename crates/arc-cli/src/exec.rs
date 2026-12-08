//! One CLI-owned native child, independent of every metadata retry.
mod accounting;
mod admission_facts;
mod births;
mod capture;
mod ci_context;
mod descriptors;
pub(crate) mod detection_gate;
mod endpoint_context;
mod entry;
mod event_key;
mod fingerprint;
mod governor;
mod launch;
// Lane A: the Managed Launcher's route (`arcctl launch`, crate::launcher).
#[path = "launcher/managed.rs"]
mod launcher_route;
mod lifecycle;
mod lineage;
mod metadata;
mod native_environment;
pub(crate) mod policy;
mod preparation;
mod project_key;
mod proof;
mod run;
mod signals;
mod stages;
mod terminal;
mod traffic;
pub(crate) mod transport;
mod usage_fields;
mod witness;
pub(crate) mod workspace_compound;
pub(crate) use capture::{capture_argv, capture_shell};
#[cfg(test)]
use entry::run_with_clocks;
pub(crate) use entry::{run, run_hook, run_with_environment};
pub(crate) use launcher_route::run as launch_managed;
use lifecycle::start_until;
pub(crate) use metadata::classify_with_project;
pub(crate) use preparation::invalid;
pub(crate) use proof::revalidate_context;
