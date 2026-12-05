//! Lane A: the Managed Launcher's run (contract D3), a module of `exec` so
//! it reuses the managed-exec spawn, signal and exit path unchanged.
//!
//! The classification is fixed to UNKNOWN/OBSERVE, so the run is the
//! lifecycle registration of any unrecognised direct command: no Traffic
//! window, permit or reservation, whatever the agent argv looks like. The
//! usage fields carry the declared vendor and the session key; they are
//! sent only to a daemon that advertises them (`usage_fields`).
use arc_ipc::jobs::usage::{SessionKey, UsageFields, Vendor};
use std::{ffi::OsString, process::ExitCode, time::Instant};

pub(crate) fn run(argv: Vec<OsString>, vendor: Vendor, session_key: SessionKey) -> ExitCode {
    let usage = UsageFields {
        vendor: Some(vendor),
        hook_overhead_ms: None,
        project_key: None,
        session_key: Some(session_key),
    };
    super::usage_fields::with_usage(Some(usage), || {
        super::run::run_with_classifier(argv, false, &Instant::now, &Instant::now, &lifecycle_only)
    })
}

fn lifecycle_only(_argv: &[OsString]) -> arc_detector::Classification {
    arc_detector::Classification {
        classification: arc_detector::JobClass::Unknown,
        locality: arc_detector::Locality::Unknown,
        reason: arc_detector::Reason::UnresolvedCommand,
        uncertainty: arc_detector::Uncertainty::Observe,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_launch_is_never_a_governed_class() {
        let class = super::lifecycle_only(&["cargo".into(), "build".into()]);
        assert_eq!(class.classification, arc_detector::JobClass::Unknown);
        assert_eq!(class.uncertainty, arc_detector::Uncertainty::Observe);
    }
}
