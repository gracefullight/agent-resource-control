//! The long-lease vocabulary (TRF-019; SRS §8.1 L649-650, §9.11 L991).
//!
//! DEV_SERVER and WATCH jobs hold a long lease that never occupies a BUILD,
//! TEST, LINT or TYPECHECK window. Each long-running reason is declared here
//! once with the one class it may carry. These pairs are carried only by the
//! negotiated `traffic.long-lease.v1` operations: `Classification::legacy`
//! projects them to UNKNOWN/UNKNOWN/UNRESOLVED_COMMAND/OBSERVE for protocol-1
//! peers, job snapshots and every reader that did not negotiate the long-lease
//! diagnostics, so no reader ever sees a dev server as BUILD. A Bun script
//! that resolves to one of these forms reports the form's own reason.
use crate::{Classification, JobClass as C, Reason as R};

/// Every long-running reason and its class.
pub const VOCABULARY: [(R, C); 6] = [
    (R::ViteDev, C::DevServer),
    (R::NextDev, C::DevServer),
    (R::WebpackServe, C::DevServer),
    (R::WebpackWatch, C::Watch),
    (R::TscWatch, C::Watch),
    (R::CargoWatch, C::Watch),
];

/// The one class a long-running reason may carry.
pub fn class_of(reason: R) -> Option<C> {
    VOCABULARY
        .iter()
        .find(|(declared, _)| *declared == reason)
        .map(|(_, class)| *class)
}

/// A DEV_SERVER or WATCH record, or any record carrying a long-running reason.
pub fn is_long_lease(classification: &Classification) -> bool {
    matches!(classification.classification, C::DevServer | C::Watch)
        || class_of(classification.reason).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Locality, Uncertainty};

    #[test]
    fn each_long_running_reason_has_one_host_local_class_and_projects_to_unknown() {
        for (reason, class) in VOCABULARY {
            let record = Classification::new(class, reason);
            assert_eq!(record.locality, Locality::HostLocal);
            assert_eq!(record.uncertainty, Uncertainty::None);
            assert!(record.is_consistent() && is_long_lease(&record));
            assert!(!record.is_catalogue_tool() && !record.is_native_tool());
            assert_eq!(
                record.legacy(),
                Classification::unknown(R::UnresolvedCommand)
            );
            for other in [C::Build, C::Test, C::Lint, C::Typecheck, C::Unknown] {
                assert!(!Classification::new(other, reason).is_consistent());
            }
        }
        // A long-lease class never carries an existing reason.
        for class in [C::DevServer, C::Watch] {
            for reason in [
                R::CargoBuild,
                R::ViteBuild,
                R::CompoundLocal,
                R::UnresolvedCommand,
            ] {
                assert!(!Classification::new(class, reason).is_consistent());
            }
        }
        assert!(!is_long_lease(&Classification::new(
            C::Build,
            R::CargoBuild
        )));
    }
}
