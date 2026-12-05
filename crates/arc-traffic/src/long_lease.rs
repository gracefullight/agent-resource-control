//! Long leases for DEV_SERVER and WATCH jobs (TRF-019; SRS §8.1 L649-650,
//! §9.11 L991).
//!
//! A long lease is a permit of its own class. It never occupies a BUILD,
//! TEST, LINT or TYPECHECK window and is never charged to the shared CPU or
//! memory budget, so a running dev server or watcher never holds back a
//! build. Each long-lease class has its own window ([`WINDOW`]) and its own
//! FIFO, which the caller determines among queued entries of that class
//! only. WATCH lease starts are additionally limited by the existing
//! start-rate bucket (`start_rate`, class `watch`); DEV_SERVER starts are
//! not rate limited. The reservation is an estimate recorded on the permit,
//! not an operating-system cap.
use crate::{Classification, Decision, Policy, PolicyError, Resources, WaitReason};
use arc_detector::JobClass;
use serde::{Deserialize, Serialize};

/// The two long-lease classes, apart from the short-job [`crate::TrafficClass`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LeaseClass {
    DevServer,
    Watch,
}

impl LeaseClass {
    /// The stored `jobs.job_class` value of this class.
    pub fn tag(self) -> &'static str {
        match self {
            Self::DevServer => "DEV_SERVER",
            Self::Watch => "WATCH",
        }
    }
}

/// Concurrent long leases per class. A runaway agent cannot start an
/// unbounded number of dev servers or watchers; ordinary use never meets it.
pub const WINDOW: u32 = 8;

/// The recorded estimate of one long lease (half a core, 512 MiB).
pub const RESERVATION: Resources = Resources {
    cpu_millis: 500,
    memory_bytes: 512 * 1024 * 1024,
};

/// Active long leases, counted apart from the four short-job windows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Leases {
    pub dev_server: u32,
    pub watch: u32,
}

impl Leases {
    pub fn count(self, class: LeaseClass) -> u32 {
        match class {
            LeaseClass::DevServer => self.dev_server,
            LeaseClass::Watch => self.watch,
        }
    }
}

/// The long-lease class of a consistent DEV_SERVER or WATCH record.
pub fn class(classification: &Classification) -> Option<LeaseClass> {
    if !classification.is_consistent() || !arc_detector::long_lease::is_long_lease(classification) {
        return None;
    }
    match classification.classification {
        JobClass::DevServer => Some(LeaseClass::DevServer),
        JobClass::Watch => Some(LeaseClass::Watch),
        _ => None,
    }
}

/// Evaluate a DEV_SERVER or WATCH record against the active long leases.
///
/// `is_fifo_head` is the oldest queued entry of the same long-lease class.
/// The short-job windows and the shared budget are never read. A record of
/// any other class is rejected; callers route it to [`crate::decide`].
pub fn decide(
    classification: Classification,
    active: Leases,
    policy: &Policy,
    is_fifo_head: bool,
) -> Result<Decision, PolicyError> {
    let class = class(&classification).ok_or(PolicyError::InvalidClassification)?;
    policy.validate()?;
    if !is_fifo_head {
        return Ok(Decision::Wait(WaitReason::Fifo));
    }
    if active.count(class) >= WINDOW {
        return Ok(Decision::Wait(WaitReason::ClassWindow));
    }
    Ok(Decision::Lease {
        class,
        reservation: RESERVATION,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Active;
    use arc_detector::Reason;

    #[test]
    fn long_leases_are_admitted_on_their_own_window_and_never_read_the_short_windows() {
        let policy = Policy::default();
        for (reason, job_class) in arc_detector::long_lease::VOCABULARY {
            let classification = Classification::recognized(job_class, reason);
            let class = class(&classification).unwrap();
            let expected = if job_class == JobClass::Watch {
                (LeaseClass::Watch, "WATCH")
            } else {
                (LeaseClass::DevServer, "DEV_SERVER")
            };
            assert_eq!((class, class.tag()), expected);
            let lease = Ok(Decision::Lease {
                class,
                reservation: RESERVATION,
            });
            assert_eq!(
                decide(classification, Leases::default(), &policy, true),
                lease
            );
            // Full short windows and an exhausted budget change nothing.
            let full = Active {
                build: 1,
                test: 1,
                lint: 1,
                typecheck: 1,
                resources: policy.budget,
            };
            assert_eq!(crate::decide(classification, full, &policy, true), lease);
            assert_eq!(
                crate::decide(classification, full, &policy, false),
                Ok(Decision::Wait(WaitReason::Fifo))
            );
            let held = Leases {
                dev_server: WINDOW,
                watch: WINDOW,
            };
            assert_eq!(
                decide(classification, held, &policy, true),
                Ok(Decision::Wait(WaitReason::ClassWindow))
            );
            // The other class's leases do not count against this one.
            let other = match class {
                LeaseClass::Watch => Leases {
                    dev_server: WINDOW,
                    watch: WINDOW - 1,
                },
                LeaseClass::DevServer => Leases {
                    dev_server: WINDOW - 1,
                    watch: WINDOW,
                },
            };
            assert_eq!(decide(classification, other, &policy, true), lease);
        }
    }

    #[test]
    fn other_records_and_inconsistent_long_lease_records_are_rejected() {
        let policy = Policy::default();
        for classification in [
            Classification::recognized(JobClass::Build, Reason::CargoBuild),
            Classification::unresolved(Reason::UnresolvedCommand),
            Classification {
                classification: JobClass::DevServer,
                ..Classification::recognized(JobClass::Watch, Reason::TscWatch)
            },
        ] {
            assert_eq!(
                decide(classification, Leases::default(), &policy, true),
                Err(PolicyError::InvalidClassification)
            );
            assert_eq!(class(&classification), None);
        }
        assert!(RESERVATION.cpu_millis <= policy.budget.cpu_millis);
        assert!(RESERVATION.memory_bytes <= policy.budget.memory_bytes);
    }
}
